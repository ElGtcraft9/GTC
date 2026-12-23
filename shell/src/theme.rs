#![allow(dead_code)] // a design system: not every token is used by every screen

//! GTC design tokens. The language is cinematic and immediate: full-bleed art
//! (the trailer) is the hero, the interface sits on top of veils and gets out
//! of the way. Everything is neutral and tinted dark; there is no accent
//! colour — white is the focus, and the art brings the colour.

/// RGBA, 8 bits a channel.
pub type Rgba = [u8; 4];

/// `#RRGGBB` at full opacity.
pub const fn rgb(hex: u32) -> Rgba {
    [
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
        255,
    ]
}

/// `#RRGGBB` at `alpha` (0..=255).
pub const fn rgba(hex: u32, alpha: u8) -> Rgba {
    let [r, g, b, _] = rgb(hex);
    [r, g, b, alpha]
}

// ---- Colour -----------------------------------------------------------------

/// The tinted dark behind everything.
pub const BG: Rgba = rgb(0x0B0D12);
/// Panels and tiles.
pub const SURFACE: Rgba = rgb(0x12151C);
pub const SURFACE_HI: Rgba = rgb(0x1A1F29);
/// A hairline on glass.
pub const STROKE: Rgba = rgba(0xFFFFFF, 30);
pub const STROKE_HI: Rgba = rgba(0xFFFFFF, 70);

pub const TEXT: Rgba = rgb(0xF4F6F8);
/// Secondary text: the same white at 66 %.
pub const TEXT_2: Rgba = rgba(0xF4F6F8, 168);
/// Tertiary text: 44 %.
pub const TEXT_3: Rgba = rgba(0xF4F6F8, 112);
/// Text on a white button.
pub const INK: Rgba = rgb(0x0A0C10);

/// The focus: pure white.
pub const FOCUS: Rgba = rgb(0xFFFFFF);
/// Glass: white at 14 % and its stronger sibling.
pub const CRYSTAL: Rgba = rgba(0xFFFFFF, 36);
pub const CRYSTAL_HI: Rgba = rgba(0xFFFFFF, 64);

pub const ERROR: Rgba = rgb(0xFF8A80);
pub const OK: Rgba = rgb(0x8FE3B0);

/// Only the logo carries the brand blue; the UI never uses it as an accent.
pub const BRAND: Rgba = rgb(0x2F6BFF);

// ---- Type -------------------------------------------------------------------

/// One family, two widths: Barlow and Barlow Condensed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Regular,
    Medium,
    SemiBold,
    CondSemiBold,
    CondBold,
}

/// Title of the focused game.
pub const TYPE_DISPLAY: f32 = 92.0;
/// Page titles.
pub const TYPE_TITLE: f32 = 60.0;
/// Shelf / section names.
pub const TYPE_SECTION: f32 = 25.0;
/// Top tabs.
pub const TYPE_TAB: f32 = 20.0;
/// Body copy.
pub const TYPE_BODY: f32 = 17.0;
/// Secondary data.
pub const TYPE_LABEL: f32 = 14.0;

// ---- Layout -----------------------------------------------------------------

/// Side margin of the screen (8 px grid: 8 · 16 · 24 · 32 · 48 · 64).
pub const MARGIN: f32 = 64.0;
/// Top bar height.
pub const TOP_BAR: f32 = 88.0;
/// Bottom hint bar.
pub const HINTS_H: f32 = 64.0;
pub const GAP: f32 = 16.0;

/// The only two shapes: 6 px corners and circles.
pub const RADIUS: f32 = 6.0;

/// Design space: everything is drawn in 1080p units and scaled to the screen.
pub const DESIGN_W: f32 = 1920.0;
pub const DESIGN_H: f32 = 1080.0;
