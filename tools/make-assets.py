#!/usr/bin/env python3
"""Builds GTC's UI assets from the source logo and trailer (needs ffmpeg).

  shell/assets/gtc_full.png  - the full hexagon + GTC wordmark, black removed
  shell/assets/gtc_mark.png  - only the hexagon mark, black removed
  shell/assets/poster.png    - a 1920x1080 frame of the trailer (hero fallback)
  build/logo-224.ppm         - the kernel boot logo (CLUT224 source)
"""
import os, struct, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = "/run/media/gt/ADATA/assets/Logotipo futurista GTC en azul y blanco.png"
TRAILER = "/run/media/gt/ADATA/assets/Official Minecraft Trailer.mp4"
ASSETS = os.path.join(ROOT, "shell", "assets")
TMP = "/tmp/opencode/gtc-assets"

def run(*a):
    subprocess.run(a, check=True)

def load_rgb(path, w, h):
    raw = os.path.join(TMP, "logo.rgb")
    run("ffmpeg", "-loglevel", "error", "-y", "-i", path, "-f", "rawvideo", "-pix_fmt", "rgb24", raw)
    return open(raw, "rb").read()

def save_rgba(rgba, w, h, out):
    raw = os.path.join(TMP, "out.rgba")
    open(raw, "wb").write(rgba)
    run("ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba",
        "-s", f"{w}x{h}", "-i", raw, "-frames:v", "1", out)

def crop_transparent(src, w, h, box, out, scale_w=None):
    x0, y0, x1, y1 = box
    cw, ch = x1 - x0, y1 - y0
    buf = bytearray(cw * ch * 4)
    for y in range(ch):
        row = ((y + y0) * w + x0) * 3
        for x in range(cw):
            r, g, b = src[row + x * 3], src[row + x * 3 + 1], src[row + x * 3 + 2]
            m = max(r, g, b)
            o = (y * cw + x) * 4
            if m < 8:
                continue
            # Un-premultiply over black so edges keep their hue.
            buf[o] = min(255, r * 255 // m)
            buf[o + 1] = min(255, g * 255 // m)
            buf[o + 2] = min(255, b * 255 // m)
            buf[o + 3] = m
    save_rgba(bytes(buf), cw, ch, out)
    print(out, cw, "x", ch)

def bbox(src, w, h, x0, y0, x1, y1, thresh=24):
    minx, miny, maxx, maxy = x1, y1, x0, y0
    for y in range(y0, y1):
        row = (y * w) * 3
        for x in range(x0, x1):
            if max(src[row + x * 3], src[row + x * 3 + 1], src[row + x * 3 + 2]) > thresh:
                if x < minx: minx = x
                if x > maxx: maxx = x
                if y < miny: miny = y
                if y > maxy: maxy = y
    pad = 6
    return (max(x0, minx - pad), max(y0, miny - pad), min(x1, maxx + 1 + pad), min(y1, maxy + 1 + pad))

def kernel_logo(mark_src, mw, mh, out):
    """80x80 CLUT224 PPM: the GTC hexagon mark centred on black."""
    W = H = 80
    rows = []
    for y in range(H):
        row = []
        for x in range(W):
            # Fit the mark in 68x68, centred, box-filtered.
            sx0 = (x - 6) * mw / 68.0
            sy0 = (y - 6) * mh / 68.0
            sx1 = (x - 5) * mw / 68.0
            sy1 = (y - 5) * mh / 68.0
            acc = [0.0, 0.0, 0.0]
            n = 0
            ix0, ix1 = int(sx0), max(int(sx0) + 1, int(sx1 + 0.999))
            iy0, iy1 = int(sy0), max(int(sy0) + 1, int(sy1 + 0.999))
            for yy in range(iy0, min(iy1, mh)):
                for xx in range(ix0, min(ix1, mw)):
                    o = (yy * mw + xx) * 4
                    a = mark_src[o + 3] / 255.0
                    acc[0] += mark_src[o] * a
                    acc[1] += mark_src[o + 1] * a
                    acc[2] += mark_src[o + 2] * a
                    n += 1
            n = max(n, 1)
            row.append(tuple(int(v / n) for v in acc))
        rows.append(row)
    # Quantise to a compact palette: the mark is only blue and white over
    # transparency, so a 12-step ramp per channel stays under 224 colours.
    def quant(c):
        if max(c) < 6:
            return (0, 0, 0)
        return tuple(min(255, ((v + 6) // 12) * 12) for v in c)
    rows = [[quant(c) for c in row] for row in rows]
    pal = {c for row in rows for c in row}
    if len(pal) > 224:
        raise SystemExit(f"kernel logo has {len(pal)} colours (max 224)")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, "w") as f:
        f.write("P3\n# GTC boot logo\n80 80\n255\n")
        for row in rows:
            for v in row:
                f.write(f"{v[0]} {v[1]} {v[2]}\n")
    print(out, "colours", len(pal))

def main():
    os.makedirs(TMP, exist_ok=True)
    os.makedirs(ASSETS, exist_ok=True)
    w, h = 1672, 941
    src = load_rgb(SRC, w, h)
    full = bbox(src, w, h, 0, 0, w, h)
    mark = bbox(src, w, h, 0, 0, 600, h)
    crop_transparent(src, w, h, full, os.path.join(ASSETS, "gtc_full.png"))
    crop_transparent(src, w, h, mark, os.path.join(ASSETS, "gtc_mark.png"))

    # Poster: a quiet sunset shot from the trailer, 1080p.
    run("ffmpeg", "-loglevel", "error", "-y", "-ss", "4.6", "-i", TRAILER, "-frames:v", "1",
        "-vf", "scale=1920:1080:force_original_aspect_ratio=increase,crop=1920:1080",
        os.path.join(ASSETS, "poster.png"))
    print(os.path.join(ASSETS, "poster.png"))

    # Kernel logo: the mark, downscaled to 80x80 for the CLUT224 boot logo.
    mk = os.path.join(ASSETS, "gtc_mark.png")
    rw = os.path.join(TMP, "mark.rgba")
    dims = subprocess.check_output(["ffprobe", "-v", "error", "-show_entries", "stream=width,height",
                                    "-of", "csv=p=0", mk]).decode().strip().split(",")
    mw, mh = int(dims[0]), int(dims[1])
    run("ffmpeg", "-loglevel", "error", "-y", "-i", mk, "-f", "rawvideo", "-pix_fmt", "rgba", rw)
    kernel_logo(open(rw, "rb").read(), mw, mh, os.path.join(ROOT, "build", "logo-224.ppm"))

if __name__ == "__main__":
    main()
