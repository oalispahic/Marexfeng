//! Colour themes: the design's backlight tints. ink/mid/soft/dim are derived
//! from the tint exactly like the design's palette() (computed offline).

use embedded_graphics::pixelcolor::Rgb565;

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Rgb565,
    pub ink: Rgb565,
    pub mid: Rgb565,
    pub soft: Rgb565,
    pub dim: Rgb565,
}

pub const THEME_NAMES: [&str; 5] = ["GREY", "BLUE", "SAND", "GREEN", "NIGHT"];

pub const THEMES: [Palette; 5] = [
    // #DADBD6
    Palette { bg: Rgb565::new(27, 54, 26), ink: Rgb565::new(2, 5, 2), mid: Rgb565::new(9, 18, 9), soft: Rgb565::new(19, 38, 18), dim: Rgb565::new(9, 19, 9) },
    // #D3DEE8
    Palette { bg: Rgb565::new(26, 55, 29), ink: Rgb565::new(2, 5, 2), mid: Rgb565::new(9, 18, 9), soft: Rgb565::new(18, 38, 20), dim: Rgb565::new(9, 19, 10) },
    // #E6DDC6
    Palette { bg: Rgb565::new(28, 55, 24), ink: Rgb565::new(2, 5, 2), mid: Rgb565::new(9, 18, 8), soft: Rgb565::new(20, 38, 17), dim: Rgb565::new(10, 19, 8) },
    // #D5E2CF
    Palette { bg: Rgb565::new(26, 56, 25), ink: Rgb565::new(2, 5, 2), mid: Rgb565::new(9, 19, 8), soft: Rgb565::new(18, 39, 18), dim: Rgb565::new(9, 20, 9) },
    // #1D2420, dark branch of the design's palette (not one of its 4 presets)
    Palette { bg: Rgb565::new(3, 9, 4), ink: Rgb565::new(29, 58, 29), mid: Rgb565::new(24, 48, 24), soft: Rgb565::new(12, 25, 12), dim: Rgb565::new(21, 44, 22) },
];

pub fn palette(i: u8) -> Palette {
    THEMES[(i as usize).min(THEMES.len() - 1)]
}
