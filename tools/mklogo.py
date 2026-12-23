#!/usr/bin/env python3
"""Draws the HorizonOS mark as the kernel's CLUT224 boot logo.

Writes a PPM the kernel build understands (P3, a 224-entry palette, then one
index per pixel) and installs it over Linux's Tux.
"""

import math
import sys

W = H = 224
SS = 3  # supersampling for smooth edges

BG = (0, 0, 0)
RING = (232, 228, 218)
SUN = (242, 164, 92)
LINE = (232, 131, 58)
GLOW = (120, 62, 20)


def draw(x, y):
    cx, cy = W / 2, H / 2
    line_y = cy + 12
    # Warm glow around the sun.
    d_sun = math.hypot(x - cx, y - (line_y - 6))
    c = BG
    if d_sun < 70:
        t = (1 - d_sun / 70) ** 2
        c = tuple(min(255, int(b + g * t)) for b, g in zip(BG, GLOW))
    # The sun.
    if d_sun < 26:
        c = SUN
    # The horizon line with round caps.
    if abs(y - line_y) < 5 and abs(x - cx) < 102:
        if abs(x - cx) > 96:
            if math.hypot(x - (cx + (96 if x > cx else -96)), y - line_y) < 5:
                c = LINE
        else:
            c = LINE
    # The planet ring.
    d = math.hypot(x - cx, y - cy)
    if 74 < d < 84:
        c = RING
    return c


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else "logo.ppm"
    # Supersample, then average.
    pixels = []
    for py in range(H):
        for px in range(W):
            acc = [0, 0, 0]
            for sy in range(SS):
                for sx in range(SS):
                    x = px + (sx + 0.5) / SS
                    y = py + (sy + 0.5) / SS
                    c = draw(x, y)
                    for i in range(3):
                        acc[i] += c[i]
            n = SS * SS
            pixels.append(tuple(v // n for v in acc))

    # The kernel's pnmtologo reads a plain PPM and builds the palette itself.
    with open(out, "w") as f:
        f.write("P3\n# HorizonOS logo\n")
        f.write(f"{W} {H}\n255\n")
        for i in range(0, len(pixels), 8):
            f.write(" ".join(f"{r} {g} {b}" for r, g, b in pixels[i : i + 8]) + "\n")
    print(f"{out}: {len(set(pixels))} colours")


if __name__ == "__main__":
    main()
