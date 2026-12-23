//! The renderer: tiny-skia for shapes and images, fontdue for text. Everything
//! is laid out in 1080p design units and scaled to the real screen, so a 720p
//! TV and a 4K monitor see the same composition.

use std::collections::HashMap;
use std::io::Cursor;
use std::rc::Rc;

use fontdue::{Font, FontSettings, Metrics};
use tiny_skia::{
    Color, FillRule, FilterQuality, LinearGradient, Paint, PathBuilder, Pattern, Pixmap, Point,
    RadialGradient, SpreadMode, Stroke, Transform,
};

use crate::theme::*;

/// An embedded image.
#[derive(Clone, Copy, Debug)]
pub enum Img {
    /// The full GTC logo (hexagon + wordmark), transparent.
    Full,
    /// The hexagon mark alone, transparent.
    Mark,
    /// A 1080p frame of the trailer, used until the video produces frames.
    Poster,
}

const FONT_BYTES: [(&[u8], Face); 5] = [
    (include_bytes!("../assets/fonts/Barlow-Regular.ttf"), Face::Regular),
    (include_bytes!("../assets/fonts/Barlow-Medium.ttf"), Face::Medium),
    (include_bytes!("../assets/fonts/Barlow-SemiBold.ttf"), Face::SemiBold),
    (
        include_bytes!("../assets/fonts/BarlowCondensed-SemiBold.ttf"),
        Face::CondSemiBold,
    ),
    (
        include_bytes!("../assets/fonts/BarlowCondensed-Bold.ttf"),
        Face::CondBold,
    ),
];

const IMG_BYTES: [(&[u8], Img); 3] = [
    (include_bytes!("../assets/gtc_full.png"), Img::Full),
    (include_bytes!("../assets/gtc_mark.png"), Img::Mark),
    (include_bytes!("../assets/poster.png"), Img::Poster),
];

fn face_index(f: Face) -> usize {
    match f {
        Face::Regular => 0,
        Face::Medium => 1,
        Face::SemiBold => 2,
        Face::CondSemiBold => 3,
        Face::CondBold => 4,
    }
}

fn color(c: Rgba) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], c[3])
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> tiny_skia::Rect {
    tiny_skia::Rect::from_xywh(x, y, w.max(0.0), h.max(0.0))
        .unwrap_or_else(|| tiny_skia::Rect::from_xywh(0.0, 0.0, 1.0, 1.0).unwrap())
}

/// A rectangle in design units.
#[derive(Clone, Copy, Debug)]
pub struct DRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl DRect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
    /// The rectangle scaled by `k` around its own centre.
    pub fn scaled(&self, k: f32) -> Self {
        let (w, h) = (self.w * k, self.h * k);
        Self {
            x: self.x + (self.w - w) / 2.0,
            y: self.y + (self.h - h) / 2.0,
            w,
            h,
        }
    }
}

/// Decodes an embedded PNG into a premultiplied RGBA pixmap.
fn decode_png(bytes: &[u8]) -> Pixmap {
    let mut dec = png::Decoder::new(Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("embedded png");
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).expect("embedded png frame");
    let (w, h) = (info.width, info.height);
    let mut out = vec![0u8; (w * h * 4) as usize];
    let px = &buf[..info.buffer_size()];
    for i in 0..(w * h) as usize {
        let (r, g, b, a) = match info.color_type {
            png::ColorType::Rgba => (px[i * 4], px[i * 4 + 1], px[i * 4 + 2], px[i * 4 + 3]),
            png::ColorType::Rgb => (px[i * 3], px[i * 3 + 1], px[i * 3 + 2], 255),
            png::ColorType::GrayscaleAlpha => (px[i * 2], px[i * 2], px[i * 2], px[i * 2 + 1]),
            png::ColorType::Grayscale => (px[i], px[i], px[i], 255),
            _ => (0, 0, 0, 0),
        };
        // tiny-skia stores premultiplied pixels.
        let a16 = a as u16;
        out[i * 4] = (r as u16 * a16 / 255) as u8;
        out[i * 4 + 1] = (g as u16 * a16 / 255) as u8;
        out[i * 4 + 2] = (b as u16 * a16 / 255) as u8;
        out[i * 4 + 3] = a;
    }
    Pixmap::from_vec(out, tiny_skia::IntSize::from_wh(w, h).expect("png size")).expect("png pixmap")
}

type Glyph = Rc<(Metrics, Vec<u8>)>;

pub struct Renderer {
    pub pm: Pixmap,
    pub w: u32,
    pub h: u32,
    /// Pixels per design unit.
    pub scale: f32,
    /// Letterbox offsets, in pixels.
    pub ox: f32,
    pub oy: f32,
    fonts: Vec<Font>,
    glyphs: HashMap<(u8, u32, char), Glyph>,
    images: [Pixmap; 3],
    /// Design-space clip for text, when a caller clips a region.
    clip: Option<DRect>,
}

impl Renderer {
    pub fn new(w: u32, h: u32) -> Self {
        let scale = (w as f32 / DESIGN_W).min(h as f32 / DESIGN_H);
        let ox = (w as f32 - DESIGN_W * scale) / 2.0;
        let oy = (h as f32 - DESIGN_H * scale) / 2.0;
        let fonts = FONT_BYTES
            .iter()
            .map(|(b, _)| Font::from_bytes(*b, FontSettings::default()).expect("bundled font"))
            .collect();
        let images = IMG_BYTES.map(|(b, _)| decode_png(b));
        Self {
            pm: Pixmap::new(w, h).expect("a pixmap"),
            w,
            h,
            scale,
            ox,
            oy,
            fonts,
            glyphs: HashMap::new(),
            images,
            clip: None,
        }
    }

    /// A pixel x from a design x.
    pub fn px(&self, x: f32) -> f32 {
        self.ox + x * self.scale
    }
    pub fn py(&self, y: f32) -> f32 {
        self.oy + y * self.scale
    }
    fn p(&self, x: f32) -> f32 {
        x * self.scale
    }

    pub fn clear(&mut self, c: Rgba) {
        self.pm.fill(Color::from_rgba8(c[0], c[1], c[2], 255));
    }

    /// Copies a video frame (opaque RGBA) over the whole canvas. When the
    /// frame's size matches the canvas this is a single copy, no filtering.
    pub fn blit_frame(&mut self, rgba: &[u8], fw: u32, fh: u32) {
        if fw == self.w && fh == self.h && rgba.len() == (fw * fh * 4) as usize {
            self.pm.data_mut().copy_from_slice(rgba);
            return;
        }
        // Different size: nearest-neighbour scaled, centre-cropped (cover).
        let pw = self.pm.width() as usize;
        let ph = self.pm.height() as usize;
        let dst = self.pm.data_mut();
        let (fw, fh) = (fw as usize, fh as usize);
        let src_aspect = fw as f32 / fh as f32;
        let dst_aspect = pw as f32 / ph as f32;
        let (cx, cy) = if src_aspect > dst_aspect {
            ((fw as f32 - fh as f32 * dst_aspect) / 2.0, 0.0)
        } else {
            (0.0, (fh as f32 - fw as f32 / dst_aspect) / 2.0)
        };
        let sw = fw as f32 - 2.0 * cx;
        let sh = fh as f32 - 2.0 * cy;
        for y in 0..ph {
            let sy = ((y as f32 + 0.5) / ph as f32 * sh + cy) as usize % fh;
            let srow = sy * fw * 4;
            let drow = y * pw * 4;
            for x in 0..pw {
                let sx = ((x as f32 + 0.5) / pw as f32 * sw + cx) as usize % fw;
                let s = srow + sx * 4;
                let d = drow + x * 4;
                dst[d] = rgba[s];
                dst[d + 1] = rgba[s + 1];
                dst[d + 2] = rgba[s + 2];
                dst[d + 3] = 255;
            }
        }
    }

    pub fn rect(&mut self, r: DRect, c: Rgba) {
        let rr = self.to_px(r);
        let mut paint = Paint::default();
        paint.set_color(color(c));
        paint.anti_alias = false;
        self.pm.fill_rect(rr, &paint, Transform::identity(), None);
    }

    /// The path of a rounded rectangle, in pixels.
    fn round_path(&self, r: DRect, radius: f32) -> Option<tiny_skia::Path> {
        let rr = self.to_px(r);
        let rad = self.p(radius).min(rr.width() / 2.0).min(rr.height() / 2.0);
        if rad <= 0.0 {
            return Some(PathBuilder::from_rect(rr));
        }
        let (x, y, w, h) = (rr.left(), rr.top(), rr.width(), rr.height());
        let mut pb = PathBuilder::new();
        pb.move_to(x + rad, y);
        pb.line_to(x + w - rad, y);
        pb.quad_to(x + w, y, x + w, y + rad);
        pb.line_to(x + w, y + h - rad);
        pb.quad_to(x + w, y + h, x + w - rad, y + h);
        pb.line_to(x + rad, y + h);
        pb.quad_to(x, y + h, x, y + h - rad);
        pb.line_to(x, y + rad);
        pb.quad_to(x, y, x + rad, y);
        pb.close();
        pb.finish()
    }

    pub fn round_rect(&mut self, r: DRect, radius: f32, c: Rgba) {
        if let Some(path) = self.round_path(r, radius) {
            let mut paint = Paint::default();
            paint.set_color(color(c));
            paint.anti_alias = true;
            self.pm
                .fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    pub fn round_stroke(&mut self, r: DRect, radius: f32, width: f32, c: Rgba) {
        if let Some(path) = self.round_path(r, radius) {
            let mut paint = Paint::default();
            paint.set_color(color(c));
            paint.anti_alias = true;
            let stroke = Stroke {
                width: self.p(width).max(0.75),
                ..Stroke::default()
            };
            self.pm
                .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, c: Rgba) {
        let mut pb = PathBuilder::new();
        pb.push_circle(self.px(cx), self.py(cy), self.p(radius));
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(color(c));
            paint.anti_alias = true;
            self.pm
                .fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    pub fn circle_stroke(&mut self, cx: f32, cy: f32, radius: f32, width: f32, c: Rgba) {
        let mut pb = PathBuilder::new();
        pb.push_circle(self.px(cx), self.py(cy), self.p(radius));
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(color(c));
            paint.anti_alias = true;
            let stroke = Stroke {
                width: self.p(width).max(0.75),
                line_cap: tiny_skia::LineCap::Round,
                ..Stroke::default()
            };
            self.pm
                .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    /// A soft radial glow: a real gradient, so it has no rings.
    pub fn glow(&mut self, cx: f32, cy: f32, radius: f32, c: Rgba) {
        let centre = Point::from_xy(self.px(cx), self.py(cy));
        let fade = |t: f32| {
            let a = (c[3] as f32 * (1.0 - t).powf(2.2)) as u8;
            [c[0], c[1], c[2], a]
        };
        let stops = vec![
            tiny_skia::GradientStop::new(0.0, color(fade(0.0))),
            tiny_skia::GradientStop::new(0.45, color(fade(0.45))),
            tiny_skia::GradientStop::new(0.75, color(fade(0.75))),
            tiny_skia::GradientStop::new(1.0, color([c[0], c[1], c[2], 0])),
        ];
        let Some(shader) = RadialGradient::new(
            centre,
            centre,
            self.p(radius),
            stops,
            SpreadMode::Pad,
            Transform::identity(),
        ) else {
            return;
        };
        let rr = self.to_px(DRect::new(
            cx - radius,
            cy - radius,
            radius * 2.0,
            radius * 2.0,
        ));
        let mut paint = Paint::default();
        paint.shader = shader;
        paint.anti_alias = true;
        self.pm.fill_rect(rr, &paint, Transform::identity(), None);
    }

    /// A vertical multi-stop gradient over `r`: `(t, colour)` with `t` 0..=1.
    pub fn gradient_v(&mut self, r: DRect, stops: &[(f32, Rgba)]) {
        let rr = self.to_px(r);
        let stops: Vec<_> = stops
            .iter()
            .map(|(t, c)| tiny_skia::GradientStop::new(*t, color(*c)))
            .collect();
        let shader = LinearGradient::new(
            Point::from_xy(rr.left(), rr.top()),
            Point::from_xy(rr.left(), rr.bottom()),
            stops,
            SpreadMode::Pad,
            Transform::identity(),
        );
        if let Some(shader) = shader {
            let mut paint = Paint::default();
            paint.shader = shader;
            paint.anti_alias = false;
            self.pm.fill_rect(rr, &paint, Transform::identity(), None);
        }
    }

    /// A horizontal multi-stop gradient over `r`.
    pub fn gradient_h(&mut self, r: DRect, stops: &[(f32, Rgba)]) {
        let rr = self.to_px(r);
        let stops: Vec<_> = stops
            .iter()
            .map(|(t, c)| tiny_skia::GradientStop::new(*t, color(*c)))
            .collect();
        let shader = LinearGradient::new(
            Point::from_xy(rr.left(), rr.top()),
            Point::from_xy(rr.right(), rr.top()),
            stops,
            SpreadMode::Pad,
            Transform::identity(),
        );
        if let Some(shader) = shader {
            let mut paint = Paint::default();
            paint.shader = shader;
            paint.anti_alias = false;
            self.pm.fill_rect(rr, &paint, Transform::identity(), None);
        }
    }

    /// Draws an embedded image stretched to `r` (or centre-cropped to fill it).
    pub fn image(&mut self, img: Img, r: DRect, cover: bool) {
        let idx = match img {
            Img::Full => 0,
            Img::Mark => 1,
            Img::Poster => 2,
        };
        let pix = &self.images[idx];
        let (iw, ih) = (pix.width() as f32, pix.height() as f32);
        let target = self.to_px(r);
        // Source rectangle to sample, in image pixels.
        let (sx, sy, sw, sh) = if cover {
            let src_aspect = iw / ih;
            let dst_aspect = target.width() / target.height().max(1.0);
            if src_aspect > dst_aspect {
                let w = ih * dst_aspect;
                ((iw - w) / 2.0, 0.0, w, ih)
            } else {
                let h = iw / dst_aspect;
                (0.0, (ih - h) / 2.0, iw, h)
            }
        } else {
            (0.0, 0.0, iw, ih)
        };
        let scale_x = target.width() / sw;
        let scale_y = target.height() / sh;
        let transform = Transform::from_scale(scale_x, scale_y)
            .post_translate(target.left() - sx * scale_x, target.top() - sy * scale_y);
        let pattern = Pattern::new(
            pix.as_ref(),
            SpreadMode::Pad,
            FilterQuality::Bilinear,
            1.0,
            transform,
        );
        let mut paint = Paint::default();
        paint.shader = pattern;
        paint.anti_alias = true;
        self.pm
            .fill_rect(target, &paint, Transform::identity(), None);
    }

    /// A ring arc from `start` to `end` degrees (0 = right, clockwise).
    #[allow(clippy::too_many_arguments)]
    pub fn arc(&mut self, cx: f32, cy: f32, radius: f32, start: f32, end: f32, width: f32, c: Rgba) {
        let steps = ((end - start).abs() / 4.0).max(2.0) as usize;
        let mut pb = PathBuilder::new();
        for i in 0..=steps {
            let t = start + (end - start) * i as f32 / steps as f32;
            let a = t.to_radians();
            let x = self.px(cx + radius * a.cos());
            let y = self.py(cy + radius * a.sin());
            if i == 0 {
                pb.move_to(x, y);
            } else {
                pb.line_to(x, y);
            }
        }
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(color(c));
            paint.anti_alias = true;
            let stroke = Stroke {
                width: self.p(width).max(1.5),
                line_cap: tiny_skia::LineCap::Round,
                ..Stroke::default()
            };
            self.pm
                .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    /// A filled polygon in design units.
    pub fn polygon(&mut self, pts: &[(f32, f32)], c: Rgba) {
        if pts.len() < 3 {
            return;
        }
        let mut pb = PathBuilder::new();
        pb.move_to(self.px(pts[0].0), self.py(pts[0].1));
        for (x, y) in &pts[1..] {
            pb.line_to(self.px(*x), self.py(*y));
        }
        pb.close();
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(color(c));
            paint.anti_alias = true;
            self.pm
                .fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    /// A straight line with round caps.
    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, c: Rgba) {
        let mut pb = PathBuilder::new();
        pb.move_to(self.px(x1), self.py(y1));
        pb.line_to(self.px(x2), self.py(y2));
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(color(c));
            paint.anti_alias = true;
            let stroke = Stroke {
                width: self.p(width).max(0.75),
                line_cap: tiny_skia::LineCap::Round,
                ..Stroke::default()
            };
            self.pm
                .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    pub fn set_clip(&mut self, clip: Option<DRect>) {
        self.clip = clip;
    }

    // ---- Text -------------------------------------------------------------

    /// Rasterised glyphs are cached; cloning the `Rc` is free.
    fn glyph(&mut self, c: char, px: f32, face: Face) -> Glyph {
        let fi = face_index(face);
        let key_px = (px * 2.0).round().max(1.0) as u32;
        let key = (fi as u8, key_px, c);
        if let Some(g) = self.glyphs.get(&key) {
            return g.clone();
        }
        let (m, mask) = self.fonts[fi].rasterize(c, key_px as f32 / 2.0);
        let g: Glyph = Rc::new((m, mask));
        self.glyphs.insert(key, g.clone());
        g
    }

    /// The advance of `text` at `size`, in design units.
    pub fn measure(&mut self, text: &str, size: f32, face: Face) -> f32 {
        let px = size * self.scale;
        let mut w = 0.0;
        for c in text.chars() {
            let g = self.glyph(c, px, face);
            w += g.0.advance_width;
        }
        w / self.scale
    }

    /// Draws `text` with its baseline at `y`. Returns its advance in design units.
    pub fn text(&mut self, text: &str, x: f32, y: f32, size: f32, face: Face, c: Rgba) -> f32 {
        self.text_tracked(text, x, y, size, face, c, 0.0)
    }

    /// As [`Self::text`], with extra space between characters in design units.
    pub fn text_tracked(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        size: f32,
        face: Face,
        c: Rgba,
        tracking: f32,
    ) -> f32 {
        let px = size * self.scale;
        let base = self.py(y);
        let mut pen = self.px(x);
        let start = pen;
        let clip = self.clip;
        let pw = self.pm.width() as i32;
        let ph = self.pm.height() as i32;
        let inv = 1.0 / self.scale;
        // Coverage tables save a division per pixel.
        let mut cover = [0f32; 256];
        for (i, v) in cover.iter_mut().enumerate() {
            *v = i as f32 / 255.0 * (c[3] as f32 / 255.0);
        }
        for ch in text.chars() {
            let g = self.glyph(ch, px, face);
            let (m, mask) = (&g.0, &g.1);
            let gx = pen + m.xmin as f32;
            let gy = base - (m.ymin + m.height as i32) as f32;
            let gw = m.width;
            let gh = m.height;
            if gw > 0 && gh > 0 && c[3] > 0 {
                let dx = gx.round() as i32;
                let dy = gy.round() as i32;
                let data = self.pm.data_mut();
                for row in 0..gh {
                    let py = dy + row as i32;
                    if py < 0 || py >= ph {
                        continue;
                    }
                    for col in 0..gw {
                        let pxx = dx + col as i32;
                        if pxx < 0 || pxx >= pw {
                            continue;
                        }
                        if let Some(cl) = clip {
                            let dxd = (pxx as f32 - self.ox) * inv;
                            let dyd = (py as f32 - self.oy) * inv;
                            if !cl.contains(dxd, dyd) {
                                continue;
                            }
                        }
                        let m = mask[row * gw + col];
                        if m == 0 {
                            continue;
                        }
                        let a = cover[m as usize];
                        let idx = (py as usize * pw as usize + pxx as usize) * 4;
                        let inv_a = 1.0 - a;
                        data[idx] = (c[0] as f32 * a + data[idx] as f32 * inv_a).round() as u8;
                        data[idx + 1] =
                            (c[1] as f32 * a + data[idx + 1] as f32 * inv_a).round() as u8;
                        data[idx + 2] =
                            (c[2] as f32 * a + data[idx + 2] as f32 * inv_a).round() as u8;
                        data[idx + 3] = 255;
                    }
                }
            }
            pen += m.advance_width + tracking * self.scale;
        }
        (pen - start) / self.scale
    }

    pub fn text_center(&mut self, text: &str, cx: f32, y: f32, size: f32, face: Face, c: Rgba) {
        let w = self.measure(text, size, face);
        self.text(text, cx - w / 2.0, y, size, face, c);
    }

    pub fn text_right(&mut self, text: &str, right: f32, y: f32, size: f32, face: Face, c: Rgba) {
        let w = self.measure(text, size, face);
        self.text(text, right - w, y, size, face, c);
    }

    /// A single paragraph wrapped to `max_w`, drawn from baseline `y` down by
    /// `line_h` a line. Returns the next baseline.
    #[allow(clippy::too_many_arguments)]
    pub fn paragraph(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        max_w: f32,
        size: f32,
        face: Face,
        c: Rgba,
        line_h: f32,
    ) -> f32 {
        let mut baseline = y;
        let mut line = String::new();
        for word in text.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if self.measure(&candidate, size, face) > max_w && !line.is_empty() {
                self.text(&line, x, baseline, size, face, c);
                baseline += line_h;
                line = word.to_owned();
            } else {
                line = candidate;
            }
        }
        if !line.is_empty() {
            self.text(&line, x, baseline, size, face, c);
            baseline += line_h;
        }
        baseline
    }

    fn to_px(&self, r: DRect) -> tiny_skia::Rect {
        rect(self.px(r.x), self.py(r.y), self.p(r.w), self.p(r.h))
    }

    pub fn save_png(&self, path: &str) -> Result<(), String> {
        self.pm.save_png(path).map_err(|e| e.to_string())
    }
}
