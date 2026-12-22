//! Catppuccin Mocha, plus the in-between shades the panel uses.
#![allow(dead_code)] // the full palette, not just the colours in use today

use rune::Color;
use rune::{Family, TextStyle};

pub const BASE: u32 = 0x1e1e2e;
pub const MANTLE: u32 = 0x181825;
pub const CRUST: u32 = 0x11111b;
pub const SURFACE0: u32 = 0x313244;
pub const SURFACE1: u32 = 0x45475a;
pub const SURFACE2: u32 = 0x585b70;
pub const OVERLAY0: u32 = 0x6c7086;
pub const OVERLAY1: u32 = 0x7f849c;
pub const OVERLAY2: u32 = 0x9399b2;
pub const SUBTEXT0: u32 = 0xa6adc8;
pub const SUBTEXT1: u32 = 0xbac2de;
pub const TEXT: u32 = 0xcdd6f4;
pub const LAVENDER: u32 = 0xb4befe;
pub const BLUE: u32 = 0x89b4fa;
pub const SAPPHIRE: u32 = 0x74c7ec;
pub const TEAL: u32 = 0x94e2d5;
pub const GREEN: u32 = 0xa6e3a1;
pub const YELLOW: u32 = 0xf9e2af;
pub const PEACH: u32 = 0xfab387;
pub const RED: u32 = 0xf38ba8;
pub const MAUVE: u32 = 0xcba6f7;
pub const ROSEWATER: u32 = 0xf5e0dc;

pub fn c(hex: u32) -> Color {
    Color::srgb(hex)
}

pub fn ca(hex: u32, alpha: f32) -> Color {
    Color::srgb(hex).alpha(alpha)
}

/// Shades between the palette's own steps, for surfaces, edges and secondary text.
pub const EDGE: u32 = 0x535362;
pub const SELECTED: u32 = 0x2a2b3d;
pub const HOVERED: u32 = 0x242535;
pub const PLACEHOLDER: u32 = 0x878ca5;
pub const MUTED: u32 = 0x9da3bd;
pub const PILL: u32 = 0x22232b;
pub const PILL_EDGE: u32 = 0x525258;
pub const CAP: u32 = 0x2c2e38;
pub const CAP_EDGE: u32 = 0x4f535f;

/// Bundled with Rune.
pub const SANS: &str = "Inter";
/// The bar's font, used here for its Nerd Font glyphs.
pub const FAMILY: &str = "LiterationMono Nerd Font";
/// kvndrsslr's sketchybar-app-font: `:safari:` shapes into Safari's glyph.
pub const APP_FONT: Family = Family::Named("sketchybar-app-font");

pub const QUERY: TextStyle = TextStyle::new(15.0, 400.0).tracking(-0.16).lh(22.0);
pub const ROW: TextStyle = TextStyle::new(13.0, 400.0).tracking(-0.13);
pub const ROW_BOLD: TextStyle = TextStyle::new(13.0, 600.0).tracking(-0.13);
pub const SMALL: TextStyle = TextStyle::new(12.5, 400.0).tracking(-0.13);
pub const SMALL_BOLD: TextStyle = TextStyle::new(12.0, 500.0);
pub const LABEL: TextStyle = TextStyle::new(12.0, 600.0);
pub const KEYCAP: TextStyle = TextStyle::new(11.0, 500.0);

/// A Nerd Font glyph.
pub const fn glyph(size: f32) -> TextStyle {
    let mut s = TextStyle::new(size, 400.0);
    s.family = Family::Named(FAMILY);
    s
}

pub const fn app_glyph(size: f32) -> TextStyle {
    let mut s = TextStyle::new(size, 400.0);
    s.family = APP_FONT;
    s
}
