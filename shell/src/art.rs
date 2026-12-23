//! Vector icons for GTC. They are quiet, single-colour glyphs; the logo itself
//! is the PNG mark in `draw::Renderer::image`.

use crate::draw::Renderer;
use crate::theme::*;

/// The play triangle.
pub fn play(r: &mut Renderer, cx: f32, cy: f32, size: f32, c: Rgba) {
    let h = size * 0.9;
    r.polygon(
        &[
            (cx - size * 0.38, cy - h),
            (cx + size * 0.55, cy),
            (cx - size * 0.38, cy + h),
        ],
        c,
    );
}

/// A cog: ring plus eight teeth.
pub fn gear(r: &mut Renderer, cx: f32, cy: f32, radius: f32, c: Rgba) {
    let ring = radius * 0.58;
    let tooth_w = radius * 0.30;
    r.circle_stroke(cx, cy, ring, radius * 0.26, c);
    for i in 0..8 {
        let a = (i as f32 * 45.0 - 45.0).to_radians();
        let (s, cs) = a.sin_cos();
        r.line(
            cx + cs * ring * 0.86,
            cy + s * ring * 0.86,
            cx + cs * (ring + tooth_w * 1.15),
            cy + s * (ring + tooth_w * 1.15),
            tooth_w,
            c,
        );
    }
    r.circle_stroke(cx, cy, radius * 0.20, radius * 0.16, c);
}

/// The power glyph: a broken ring and a vertical stroke at the top.
pub fn power(r: &mut Renderer, cx: f32, cy: f32, radius: f32, c: Rgba) {
    let w = radius * 0.17;
    r.arc(cx, cy, radius * 0.82, -52.0, 232.0, w, c);
    r.line(cx, cy - radius * 1.08, cx, cy - radius * 0.12, w, c);
}

/// A restart arrow: an almost full ring with an arrowhead.
pub fn restart(r: &mut Renderer, cx: f32, cy: f32, radius: f32, c: Rgba) {
    let w = radius * 0.17;
    r.arc(cx, cy, radius * 0.80, -40.0, 280.0, w, c);
    // Arrowhead at the open end (upper right, moving clockwise).
    let a = (-40.0f32).to_radians();
    let (s, co) = a.sin_cos();
    let p = (cx + co * radius * 0.80, cy + s * radius * 0.80);
    let t = (co, s);
    let n = (-s, co);
    let s1 = radius * 0.42;
    r.polygon(
        &[
            (p.0 + t.0 * radius * 0.38, p.1 + t.1 * radius * 0.38),
            (p.0 - t.0 * radius * 0.20 + n.0 * s1, p.1 - t.1 * radius * 0.20 + n.1 * s1),
            (p.0 - t.0 * radius * 0.20 - n.0 * s1, p.1 - t.1 * radius * 0.20 - n.1 * s1),
        ],
        c,
    );
}

/// A crescent moon for suspend.
pub fn moon(r: &mut Renderer, cx: f32, cy: f32, radius: f32, c: Rgba) {
    let mut pts = Vec::new();
    let steps = 24;
    // Outer arc: from 50° to 310° going clockwise through the bottom/left.
    for i in 0..=steps {
        let a = (50.0 + (310.0 - 50.0) * i as f32 / steps as f32).to_radians();
        pts.push((cx + a.cos() * radius, cy + a.sin() * radius));
    }
    // Inner arc: back from 310° to 50° along a circle shifted right.
    let off = radius * 0.42;
    let inner_r = radius * 0.86;
    for i in 0..=steps {
        let a = (310.0 + (50.0 - 310.0) * i as f32 / steps as f32).to_radians();
        // Intersect with the outer circle's crescent: shrink so it curves inward.
        pts.push((cx + off + a.cos() * inner_r, cy + a.sin() * inner_r));
    }
    r.polygon(&pts, c);
}

/// A chevron `>` (or `<` when `right` is false).
pub fn chevron(r: &mut Renderer, cx: f32, cy: f32, size: f32, right: bool, c: Rgba) {
    let d = if right { 1.0 } else { -1.0 };
    let w = size * 0.26;
    r.line(cx - d * size * 0.35, cy - size * 0.7, cx + d * size * 0.35, cy, w, c);
    r.line(cx + d * size * 0.35, cy, cx - d * size * 0.35, cy + size * 0.7, w, c);
}

/// A pill-shaped toggle. `on` fills the track white and puts the knob right.
pub fn toggle(r: &mut Renderer, x: f32, cy: f32, on: bool) {
    let (w, h) = (52.0, 28.0);
    if on {
        r.round_rect(crate::draw::DRect::new(x, cy - h / 2.0, w, h), h / 2.0, FOCUS);
        r.circle(x + w - h / 2.0, cy, h / 2.0 - 4.0, INK);
    } else {
        r.round_rect(crate::draw::DRect::new(x, cy - h / 2.0, w, h), h / 2.0, CRYSTAL);
        r.circle_stroke(x + h / 2.0, cy, h / 2.0 - 6.0, 2.0, TEXT_2);
    }
}
