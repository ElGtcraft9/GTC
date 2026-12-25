#!/usr/bin/env python3
"""Boots GTC in QEMU (UEFI, headless) and drives it through the monitor.

Usage:
  qtest.py --work DIR [--iso ISO] [--disk IMG] [--vars FILE] [--mem 4096]
           --events "5:shot,12:ret,40:shot" [--duration 50]

Events are seconds (from QEMU start) and an action:
  shot            screendump to WORK/shots/t<N>s.ppm (+ .png)
  <qemu key>      sendkey, e.g. ret, esc, left, right, up, down, tab,
                  shift-a, q, e, i, f, spc, backspace
  wait:<seconds>  mark (no-op; the next event's time adds the delay)
  type:<text>     types ASCII letters, digits, underscores and spaces
Serial output goes to WORK/serial.log. The QEMU pid is stored in WORK/qemu.pid.
With --detach the script returns after starting QEMU and connecting; use
--monitor CMD later? Not supported; keep it simple: one run, then exit.
"""
import argparse
import os
import shutil
import socket
import string
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--work", required=True)
    ap.add_argument("--iso")
    ap.add_argument("--root9p", help="test-only writable rootfs directory")
    ap.add_argument("--kernel", help="kernel for --root9p")
    ap.add_argument("--initrd", help="test initramfs for --root9p")
    ap.add_argument("--disk", action="append", default=[])
    ap.add_argument("--vars")
    ap.add_argument("--mem", type=int, default=4096)
    ap.add_argument("--cpus", type=int, default=4)
    ap.add_argument("--events", default="")
    ap.add_argument("--duration", type=float, default=0)
    args = ap.parse_args()
    if args.root9p and not (args.kernel and args.initrd):
        ap.error("--root9p requires --kernel and --initrd")

    tools = os.path.join(ROOT, "tools")
    qemu = os.path.join(tools, "qemu-root/usr/bin/qemu-system-x86_64")
    env = dict(os.environ)
    env["LD_LIBRARY_PATH"] = os.path.join(tools, "qemu-root/usr/lib")
    env["QEMU_MODULE_DIR"] = os.path.join(tools, "qemu-root/usr/lib/qemu")
    ovmf = os.path.join(tools, "qemu-root/usr/share/edk2/x64")
    work = os.path.abspath(args.work)
    os.makedirs(os.path.join(work, "shots"), exist_ok=True)
    vars_path = args.vars or os.path.join(work, "vars.fd")
    if not os.path.exists(vars_path):
        shutil.copyfile(os.path.join(ovmf, "OVMF_VARS.4m.fd"), vars_path)
    serial = os.path.join(work, "serial.log")
    sock_path = os.path.join(work, "mon.sock")
    for p in (serial, sock_path):
        if os.path.exists(p):
            os.unlink(p)

    cmd = [
        qemu,
        "-machine", "q35",
        "-cpu", "host",
        "-enable-kvm",
        "-m", str(args.mem),
        "-smp", str(args.cpus),
        "-drive", f"if=pflash,format=raw,readonly=on,file={ovmf}/OVMF_CODE.4m.fd",
        "-drive", f"if=pflash,format=raw,file={vars_path}",
        "-L", os.path.join(tools, "qemu-root/usr/share/qemu"),
        "-display", "none",
        "-serial", f"file:{serial}",
        "-monitor", f"unix:{sock_path},server,nowait",
        "-device", "virtio-vga",
        "-device", "qemu-xhci",
        "-device", "usb-kbd",
        "-device", "usb-tablet",
        "-netdev", "user,id=n0",
        "-device", "e1000,netdev=n0",
        "-no-reboot",
    ]
    if args.iso:
        cmd += ["-cdrom", args.iso]
    if args.root9p:
        cmd += [
            "-kernel", os.path.abspath(args.kernel),
            "-initrd", os.path.abspath(args.initrd),
            "-append", "console=tty0 console=ttyS0",
            "-virtfs", f"local,path={os.path.abspath(args.root9p)},mount_tag=root,security_model=none",
        ]
    for disk in args.disk:
        cmd += ["-drive", f"file={disk},format=raw,if=virtio,cache=unsafe"]
    proc = subprocess.Popen(cmd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    with open(os.path.join(work, "qemu.pid"), "w") as f:
        f.write(str(proc.pid))
    print(f"qemu pid {proc.pid} work {work}", flush=True)

    # Wait for the monitor socket.
    s = socket.socket(socket.AF_UNIX)
    deadline = time.time() + 20
    while time.time() < deadline:
        try:
            s.connect(sock_path)
            break
        except OSError:
            time.sleep(0.2)
    else:
        proc.kill()
        sys.exit("no qemu monitor socket")

    def send(line):
        s.sendall((line + "\n").encode())
        time.sleep(0.15)

    key_names = set(string.ascii_lowercase + string.digits) | {
        "left", "right", "up", "down", "ret", "esc", "tab", "spc",
        "backspace", "shift", "minus",
    }

    def sendkey(spec):
        keys = spec.replace("+", "-").split("-")
        keys = ["ret" if key == "enter" else key for key in keys]
        for key in keys:
            if key not in key_names:
                print(f"  (unknown key {key})")
                return
        send("sendkey " + "-".join(keys))

    def send_text(text):
        for ch in text:
            if ch in string.ascii_letters:
                sendkey(ch.lower() if ch.islower() else "shift-" + ch.lower())
            elif ch in string.digits:
                sendkey(ch)
            elif ch == "_":
                sendkey("shift-minus")
            elif ch == " ":
                sendkey("spc")
            time.sleep(0.05)

    events = []
    for item in args.events.split(","):
        item = item.strip()
        if not item:
            continue
        at, what = item.split(":", 1)
        events.append((float(at), what))
    events.sort()
    start = time.time()
    shots = 0
    for at, what in events:
        delay = start + at - time.time()
        if delay > 0:
            time.sleep(delay)
        if what == "shot":
            path = os.path.join(work, "shots", f"t{int(at)}s_{shots}.ppm")
            shots += 1
            send(f"screendump {path}")
            time.sleep(0.4)
        elif what.startswith("type:"):
            send_text(what[5:])
        elif what.startswith("wait:"):
            time.sleep(float(what[5:]))
        else:
            sendkey(what)
    if args.duration:
        remain = start + args.duration - time.time()
        if remain > 0:
            time.sleep(remain)
    send("quit")
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()

    # Convert screenshots to PNG (the helper uses only the standard library).
    for name in sorted(os.listdir(os.path.join(work, "shots"))):
        if not name.endswith(".ppm"):
            continue
        src = os.path.join(work, "shots", name)
        dst = src[:-4] + ".png"
        subprocess.run([sys.executable, os.path.join(tools, "ppm2png.py"), src, dst],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        os.unlink(src)
    print("--- serial (tail) ---")
    if os.path.exists(serial):
        with open(serial, errors="replace") as f:
            print("".join(f.readlines()[-25:]))
    print("--- shots ---")
    for name in sorted(os.listdir(os.path.join(work, "shots"))):
        if name.endswith(".png"):
            print(os.path.join(work, "shots", name))


if __name__ == "__main__":
    main()
