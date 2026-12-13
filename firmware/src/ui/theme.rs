//! Colour themes: the 8 backlight swatches on the design's main page
//! (Main.dc.html). ink/mid/soft/dim are derived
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

pub const THEME_NAMES: [&str; 8] = ["GRAY", "GREEN", "AMBER", "ORANGE", "BLUE", "ICE", "UNLIT", "NEGATIVE"];

pub const THEMES: [Palette; 8] = [
    // GRAY #DADBD6
    Palette { bg: Rgb565::new(27, 54, 26), ink: Rgb565::new(2, 5, 2), mid: Rgb565::new(9, 18, 9), soft: Rgb565::new(19, 38, 18), dim: Rgb565::new(9, 19, 9) },
    // GREEN #A6CC6A
    Palette { bg: Rgb565::new(20, 51, 13), ink: Rgb565::new(2, 5, 1), mid: Rgb565::new(7, 17, 4), soft: Rgb565::new(14, 35, 9), dim: Rgb565::new(7, 18, 4) },
    // AMBER #F2B04A
    Palette { bg: Rgb565::new(30, 44, 9), ink: Rgb565::new(3, 4, 0), mid: Rgb565::new(10, 15, 3), soft: Rgb565::new(21, 30, 6), dim: Rgb565::new(10, 15, 3) },
    // ORANGE #F28C3A
    Palette { bg: Rgb565::new(30, 35, 7), ink: Rgb565::new(3, 3, 0), mid: Rgb565::new(10, 12, 2), soft: Rgb565::new(21, 24, 5), dim: Rgb565::new(10, 12, 2) },
    // BLUE #8EC5EA
    Palette { bg: Rgb565::new(17, 49, 29), ink: Rgb565::new(1, 5, 2), mid: Rgb565::new(6, 16, 10), soft: Rgb565::new(12, 34, 20), dim: Rgb565::new(6, 17, 10) },
    // ICE #E4EEF2
    Palette { bg: Rgb565::new(28, 59, 30), ink: Rgb565::new(2, 6, 3), mid: Rgb565::new(9, 20, 10), soft: Rgb565::new(20, 41, 21), dim: Rgb565::new(10, 21, 10) },
    // UNLIT #A4A698
    Palette { bg: Rgb565::new(20, 41, 19), ink: Rgb565::new(2, 4, 1), mid: Rgb565::new(7, 14, 6), soft: Rgb565::new(14, 29, 13), dim: Rgb565::new(7, 14, 6) },
    // NEGATIVE #2A55B0
    Palette { bg: Rgb565::new(5, 21, 22), ink: Rgb565::new(29, 59, 30), mid: Rgb565::new(24, 51, 29), soft: Rgb565::new(13, 34, 25), dim: Rgb565::new(22, 48, 28) },
];

pub fn palette(i: u8) -> Palette {
    THEMES[(i as usize).min(THEMES.len() - 1)]
}
