#!/usr/bin/env python3
"""Converts a binary PPM (P6) to PNG with the standard library only."""

import struct
import sys
import zlib


def read_ppm(path):
    data = open(path, "rb").read()
    fields = []
    i = 0
    while len(fields) < 4:
        while i < len(data) and data[i : i + 1].isspace():
            i += 1
        if data[i : i + 1] == b"#":
            while i < len(data) and data[i] != 10:
                i += 1
            continue
        start = i
        while i < len(data) and not data[i : i + 1].isspace():
            i += 1
        fields.append(data[start:i])
    i += 1
    magic, w, h, maxv = fields[0], int(fields[1]), int(fields[2]), int(fields[3])
    assert magic == b"P6", magic
    return w, h, maxv, data[i:]


def png(path, w, h, rgb):
    out = bytearray(b"\x89PNG\r\n\x1a\n")

    def chunk(tag, payload):
        out.extend(struct.pack(">I", len(payload)))
        out.extend(tag)
        out.extend(payload)
        out.extend(struct.pack(">I", zlib.crc32(tag + payload) & 0xFFFFFFFF))

    chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
    raw = bytearray()
    stride = w * 3
    for y in range(h):
        raw.append(0)
        raw.extend(rgb[y * stride : (y + 1) * stride])
    chunk(b"IDAT", zlib.compress(bytes(raw), 6))
    chunk(b"IEND", b"")
    open(path, "wb").write(out)


def main():
    src, dst = sys.argv[1], sys.argv[2]
    w, h, _, rgb = read_ppm(src)
    png(dst, w, h, rgb)
    print(dst)


if __name__ == "__main__":
    main()
