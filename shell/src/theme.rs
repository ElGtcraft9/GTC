//! Shared colors, typefaces and layout units.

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

pub const BG: Rgba = rgb(0x0B0D12);
pub const SURFACE: Rgba = rgb(0x12151C);
pub const SURFACE_HI: Rgba = rgb(0x1A1F29);

pub const TEXT: Rgba = rgb(0xF4F6F8);
pub const TEXT_2: Rgba = rgba(0xF4F6F8, 168);
/// Text on a white button.
pub const INK: Rgba = rgb(0x0A0C10);

pub const FOCUS: Rgba = rgb(0xFFFFFF);
pub const CRYSTAL: Rgba = rgba(0xFFFFFF, 36);
pub const CRYSTAL_HI: Rgba = rgba(0xFFFFFF, 64);

pub const ERROR: Rgba = rgb(0xFF8A80);

/// One family, two widths: Barlow and Barlow Condensed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Regular,
    Medium,
    SemiBold,
    CondSemiBold,
    CondBold,
}

pub const TYPE_DISPLAY: f32 = 92.0;
pub const TYPE_TITLE: f32 = 60.0;
pub const TYPE_TAB: f32 = 20.0;
pub const MARGIN: f32 = 64.0;
pub const RADIUS: f32 = 6.0;

/// Design space: everything is drawn in 1080p units and scaled to the screen.
pub const DESIGN_W: f32 = 1920.0;
pub const DESIGN_H: f32 = 1080.0;
