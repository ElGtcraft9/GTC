#!/usr/bin/env python3
"""Minimal PNG info: size, unique colours, mean RGB, white-pixel fraction.

Handles 8-bit RGB/RGBA, non-interlaced. Enough for headless audit screenshots.
Usage: pnginfo.py FILE [FILE...]
"""
import struct
import sys
import zlib


def read_png(path):
    data = open(path, "rb").read()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", "not a PNG"
    pos = 8
    idat = b""
    w = h = bit = ctype = None
    while pos < len(data):
        (ln,) = struct.unpack(">I", data[pos:pos + 4])
        typ = data[pos + 4:pos + 8]
        chunk = data[pos + 8:pos + 8 + ln]
        if typ == b"IHDR":
            w, h, bit, ctype, _, _, _ = struct.unpack(">IIBBBBB", chunk)
        elif typ == b"IDAT":
            idat += chunk
        elif typ == b"IEND":
            break
        pos += 12 + ln
    assert bit == 8, f"bit depth {bit}"
    ch = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[ctype]
    raw = zlib.decompress(idat)
    stride = w * ch
    out = bytearray()
    prev = bytearray(stride)
    p = 0
    for y in range(h):
        f = raw[p]
        p += 1
        line = bytearray(raw[p:p + stride])
        p += stride
        if f == 1:
            for i in range(ch, stride):
                line[i] = (line[i] + line[i - ch]) & 0xFF
        elif f == 2:
            for i in range(stride):
                line[i] = (line[i] + prev[i]) & 0xFF
        elif f == 3:
            for i in range(stride):
                a = line[i - ch] if i >= ch else 0
                line[i] = (line[i] + ((a + prev[i]) >> 1)) & 0xFF
        elif f == 4:
            for i in range(stride):
                a = line[i - ch] if i >= ch else 0
                b = prev[i]
                c = prev[i - ch] if i >= ch else 0
                pa = abs(b - c)
                pb = abs(a - c)
                pc = abs(a + b - 2 * c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                line[i] = (line[i] + pr) & 0xFF
        out += line
        prev = line
    return w, h, ch, bytes(out)


def main():
    for path in sys.argv[1:]:
        w, h, ch, px = read_png(path)
        n = w * h
        total = [0, 0, 0]
        white = 0
        colors = set()
        for i in range(0, n * ch, ch):
            r, g, b = px[i], px[i + 1], px[i + 2]
            total[0] += r
            total[1] += g
            total[2] += b
            if r > 240 and g > 240 and b > 240:
                white += 1
            colors.add((r, g, b))
        print(f"{path}: {w}x{h} ch={ch} colours={len(colors)} "
              f"mean=({total[0] // n},{total[1] // n},{total[2] // n}) white={white // n:.2%}")


if __name__ == "__main__":
    main()
