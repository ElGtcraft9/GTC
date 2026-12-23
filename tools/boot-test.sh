#!/bin/bash
# Boots a GTC ISO in QEMU (UEFI, no window) and keeps screenshots.
# Usage: boot-test.sh [ISO] [seconds...]
set -euo pipefail
ROOT=/run/media/gt/ADATA/horizonos
TOOLS=$ROOT/tools
QEMU=$TOOLS/qemu-root/usr/bin/qemu-system-x86_64
export LD_LIBRARY_PATH=$TOOLS/qemu-root/usr/lib
export QEMU_MODULE_DIR=$TOOLS/qemu-root/usr/lib/qemu
ISO=${1:-/run/media/gt/ADATA/GTC-Live-1.0-x86_64.iso}
shift || true
SHOTS=("$@")
[ ${#SHOTS[@]} -eq 0 ] && SHOTS=(25 50 80)

WORK=$(mktemp -d /tmp/opencode/horizonos-boot.XXXXXX)
cp "$TOOLS/qemu-root/usr/share/edk2/x64/OVMF_VARS.4m.fd" "$WORK/vars.fd"
mkdir -p "$WORK/shots"

"$QEMU" -machine q35 -cpu "${QEMU_CPU:-max}" -m 3072 -smp 4 \
    -drive if=pflash,format=raw,readonly=on,file="$TOOLS/qemu-root/usr/share/edk2/x64/OVMF_CODE.4m.fd" \
    -drive if=pflash,format=raw,file="$WORK/vars.fd" \
    -L "$TOOLS/qemu-root/usr/share/qemu" \
    -cdrom "$ISO" \
    -display none \
    -serial "file:$WORK/serial.log" \
    -monitor "unix:$WORK/mon.sock,server,nowait" \
    -device virtio-vga \
    -device qemu-xhci -device usb-kbd -device usb-tablet \
    -netdev user,id=n0 -device e1000,netdev=n0 \
    -no-reboot &
QPID=$!
echo "qemu pid $QPID, work $WORK"

python3 - "$WORK" "${SHOTS[@]}" <<'EOF'
import os, socket, sys, time
work = sys.argv[1]
shots = [int(s) for s in sys.argv[2:]]
# KEYS="35:ret,45:down" sends monitor keys at those seconds.
keys = []
for item in os.environ.get("KEYS", "").split(","):
    if item:
        at, key = item.split(":", 1)
        keys.append((int(at), key))
events = [(t, "shot") for t in shots] + [(t, k) for t, k in keys]
events.sort()
sock_path = os.path.join(work, "mon.sock")
# OVMF + boot can take a while; the monitor socket appears at once.
deadline = time.time() + max(shots) + 30
s = socket.socket(socket.AF_UNIX)
while time.time() < deadline:
    try:
        s.connect(sock_path)
        break
    except OSError:
        time.sleep(0.5)
else:
    sys.exit("no qemu monitor")
start = time.time()
n = 0
for at, what in events:
    while time.time() - start < at:
        time.sleep(0.3)
    if what == "shot":
        path = os.path.join(work, "shots", f"shot{n}_{at}s.ppm")
        n += 1
        s.sendall(f"screendump {path}\n".encode())
    else:
        s.sendall(f"sendkey {what}\n".encode())
    time.sleep(0.8)
s.sendall(b"quit\n")
EOF
sleep 2
kill $QPID 2>/dev/null || true
wait $QPID 2>/dev/null || true

for p in "$WORK"/shots/*.ppm; do
    [ -e "$p" ] || continue
    python3 "$TOOLS/ppm2png.py" "$p" "${p%.ppm}.png" >/dev/null
done
echo "=== serial log ==="
tail -40 "$WORK/serial.log" 2>/dev/null || true
echo "=== shots ==="
ls -la "$WORK"/shots/*.png 2>/dev/null || true
echo "$WORK"
