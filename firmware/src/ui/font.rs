//! Tiny bitmap font engine for the generated Silkscreen / VT323 glyphs.
//! Every glyph cell is painted (ink or background), so text never needs a
//! clear first and never flickers.

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

pub struct Font {
    /// Cell height in pixels.
    pub h: u8,
    /// Fixed advance (0 = proportional: glyph width + 1).
    pub mono: u8,
    /// Rows are u16 (true) or u8 (false), MSB = leftmost pixel.
    pub wide: bool,
    /// Glyph widths for ' '..='~'.
    pub widths: &'static [u8],
    pub rows: &'static [u8],
}

fn idx(c: u8) -> usize {
    if (32..127).contains(&c) {
        (c - 32) as usize
    } else {
        (b'?' - 32) as usize
    }
}

impl Font {
    pub fn adv(&self, c: u8) -> i32 {
        if self.mono > 0 {
            self.mono as i32
        } else {
            self.widths[idx(c)] as i32 + 1
        }
    }

    /// Width of `s` without the trailing 1 px gap of proportional fonts.
    pub fn width(&self, s: &str) -> i32 {
        let w: i32 = s.bytes().map(|c| self.adv(c)).sum();
        if self.mono == 0 && w > 0 {
            w - 1
        } else {
            w
        }
    }

    fn bit(&self, g: usize, r: usize, c: usize) -> bool {
        if c >= self.widths[g] as usize {
            return false;
        }
        let h = self.h as usize;
        if self.wide {
            let o = (g * h + r) * 2;
            let v = ((self.rows[o] as u16) << 8) | self.rows[o + 1] as u16;
            c < 16 && v & (0x8000 >> c) != 0
        } else {
            c < 8 && self.rows[g * h + r] & (0x80 >> c) != 0
        }
    }
}

/// Draw `s` with its top-left at (x, y); returns the x after the last glyph.
pub fn text<D: DrawTarget<Color = Rgb565> + ?Sized>(
    d: &mut D,
    f: &Font,
    s: &str,
    x: i32,
    y: i32,
    fg: Rgb565,
    bg: Rgb565,
) -> i32 {
    let mut x = x;
    for c in s.bytes() {
        let a = f.adv(c);
        let g = idx(c);
        let area = Rectangle::new(Point::new(x, y), Size::new(a as u32, f.h as u32));
        let colors = (0..f.h as usize)
            .flat_map(move |r| (0..a as usize).map(move |cc| (r, cc)))
            .map(|(r, cc)| if f.bit(g, r, cc) { fg } else { bg });
        d.fill_contiguous(&area, colors).ok();
        x += a;
    }
    x
}

pub fn text_right<D: DrawTarget<Color = Rgb565> + ?Sized>(
    d: &mut D, f: &Font, s: &str, right: i32, y: i32, fg: Rgb565, bg: Rgb565,
) {
    text(d, f, s, right - f.width(s), y, fg, bg);
}

pub fn text_center<D: DrawTarget<Color = Rgb565> + ?Sized>(
    d: &mut D, f: &Font, s: &str, cx: i32, y: i32, fg: Rgb565, bg: Rgb565,
) {
    text(d, f, s, cx - f.width(s) / 2, y, fg, bg);
}
