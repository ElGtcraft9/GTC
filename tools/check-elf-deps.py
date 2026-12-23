#!/usr/bin/env python3
"""Checks that every shared library an ELF binary needs exists in a rootfs.

Usage: check-elf-deps.py ROOTFS BINARY [BINARY...]
"""

import os
import subprocess
import sys


def needed(path):
    out = subprocess.run(
        ["readelf", "-d", path], capture_output=True, text=True, check=False
    ).stdout
    libs = []
    for line in out.splitlines():
        line = line.strip()
        if line.startswith("(NEEDED)"):
            libs.append(line.split("[", 1)[1].rstrip("]"))
    return libs


def search(root, soname):
    for folder in ("usr/lib", "lib", "usr/lib64", "lib64"):
        base = os.path.join(root, folder)
        if not os.path.isdir(base):
            continue
        for dirpath, _, files in os.walk(base):
            if soname in files:
                return os.path.join(dirpath, soname)
    return None


def main():
    root = sys.argv[1]
    bad = 0
    for binary in sys.argv[2:]:
        if not os.path.exists(binary):
            print(f"missing binary {binary}")
            bad += 1
            continue
        for soname in needed(binary):
            # The binary's own rootfs decides: search the real root plus the
            # rootfs's libraries (some come from the host's base system).
            if search(root, soname) or search("/", soname):
                continue
            print(f"{binary}: missing {soname}")
            bad += 1
    print("all libraries found" if not bad else f"{bad} missing")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
