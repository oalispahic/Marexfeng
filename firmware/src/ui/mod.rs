//! Monochrome UI (160x128): white on black, inverse bars for selection.
//! Regions are redrawn only when what they show changes.

use embedded_graphics::draw_target::DrawTarget;
use embedded_graphics::mono_font::{
    ascii::{FONT_10X20, FONT_6X10},
    MonoFont, MonoTextStyleBuilder,
};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::{Baseline, Text};

use crate::app::{App, MenuItem, Screen, BACKLIGHT_CHOICES, MENU, WX_FREQS};
use crate::device::radio::Power;
use crate::fmt::Buf;
use crate::settings::StatusInfo;

pub const W: i32 = 160;
pub const H: i32 = 128;
const BG: Rgb565 = Rgb565::BLACK;
const FG: Rgb565 = Rgb565::WHITE;
const STATUS_H: i32 = 12;
const FOOTER_Y: i32 = 116;
const MAIN_Y: i32 = STATUS_H + 1;
const MAIN_H: i32 = FOOTER_Y - MAIN_Y - 1;
const ROW_H: i32 = 12;
const MENU_ROWS: i32 = 8;

fn fill<D: DrawTarget<Color = Rgb565>>(d: &mut D, x: i32, y: i32, w: i32, h: i32, c: Rgb565) {
    if w > 0 && h > 0 {
        Rectangle::new(Point::new(x, y), Size::new(w as u32, h as u32))
            .into_styled(PrimitiveStyle::with_fill(c))
            .draw(d)
            .ok();
    }
}

fn text<D: DrawTarget<Color = Rgb565>>(d: &mut D, s: &str, x: i32, y: i32, font: &MonoFont, inv: bool) {
    let (fg, bg) = if inv { (BG, FG) } else { (FG, BG) };
    let style = MonoTextStyleBuilder::new().font(font).text_color(fg).background_color(bg).build();
    Text::with_baseline(s, Point::new(x, y), style, Baseline::Top).draw(d).ok();
}

fn small<D: DrawTarget<Color = Rgb565>>(d: &mut D, s: &str, x: i32, y: i32, inv: bool) {
    text(d, s, x, y, &FONT_6X10, inv);
}

fn small_right<D: DrawTarget<Color = Rgb565>>(d: &mut D, s: &str, right: i32, y: i32, inv: bool) {
    small(d, s, right - 6 * s.len() as i32, y, inv);
}

fn centered<D: DrawTarget<Color = Rgb565>>(d: &mut D, s: &str, y: i32, font: &MonoFont, inv: bool) {
    let cw = font.character_size.width as i32;
    text(d, s, (W - cw * s.len() as i32) / 2, y, font, inv);
}

pub fn clear<D: DrawTarget<Color = Rgb565>>(d: &mut D) {
    fill(d, 0, 0, W, H, BG);
}

pub fn draw_boot<D: DrawTarget<Color = Rgb565>>(d: &mut D, chip_id: u16, cal_ok: bool) {
    clear(d);
    centered(d, "MAREX 5RH", 30, &FONT_10X20, false);
    let mut b: Buf<24> = Buf::new();
    b.s("v").s(env!("CARGO_PKG_VERSION")).s(" ").s(env!("MAREX_GIT_REV"));
    centered(d, b.as_str(), 60, &FONT_6X10, false);
    let mut c: Buf<24> = Buf::new();
    c.s("RF ").hex16(chip_id).s(if chip_id == 0x4829 { " OK" } else { " ??" });
    centered(d, c.as_str(), 76, &FONT_6X10, false);
    centered(d, if cal_ok { "Calibration OK" } else { "NO CALIBRATION" }, 92, &FONT_6X10, !cal_ok);
}

pub fn draw_pc_link<D: DrawTarget<Color = Rgb565>>(d: &mut D) {
    clear(d);
    centered(d, "PC LINK", 44, &FONT_10X20, false);
    centered(d, "reading memory...", 72, &FONT_6X10, false);
}

/// Cheap change-detection keys per region.
pub struct UiState {
    status: u32,
    main: u32,
    rssi: i32,
    footer: u32,
    first: bool,
}

impl UiState {
    pub const fn new() -> Self {
        UiState { status: 0, main: 0, rssi: i32::MIN, footer: 0, first: true }
    }
}

fn mix(h: u32, v: u32) -> u32 {
    (h ^ v).wrapping_mul(0x0100_0193)
}

fn power_char(p: Power) -> &'static str {
    match p {
        Power::Low => "L",
        Power::Mid => "M",
        Power::High => "H",
    }
}

fn status_info(app: &App, b: &mut Buf<12>) {
    match app.settings.status_info {
        StatusInfo::Voltage => {
            let cv = app.battery_cv();
            b.u(cv / 100, 1).ch(b'.').u((cv % 100) / 10, 1).ch(b'V');
        }
        StatusInfo::Uptime => {
            let s = app.uptime_s();
            b.u(s / 3600, 1).ch(b':').u((s / 60) % 60, 2).ch(b':').u(s % 60, 2);
        }
    }
}

fn draw_status<D: DrawTarget<Color = Rgb565>>(d: &mut D, app: &App) {
    fill(d, 0, 0, W, STATUS_H, BG);
    let mut x = 1;
    let mut tag = |d: &mut D, s: &str, inv: bool| {
        small(d, s, x, 1, inv);
        x += 6 * s.len() as i32 + 4;
    };
    if app.transmitting {
        tag(d, "TX", true);
    } else if app.audio_open {
        tag(d, "RX", true);
    }
    tag(d, power_char(app.settings.power), false);
    tag(d, if app.settings.wide { "W" } else { "N" }, false);
    if app.monitor {
        tag(d, "MON", false);
    }
    if app.locked {
        tag(d, "LCK", false);
    }
    let mut b: Buf<12> = Buf::new();
    status_info(app, &mut b);
    small_right(d, b.as_str(), W - 1, 1, false);
    fill(d, 0, STATUS_H, W, 1, FG);
}

fn status_key(app: &App) -> u32 {
    let mut h = 1;
    h = mix(h, app.transmitting as u32 | (app.audio_open as u32) << 1 | (app.monitor as u32) << 2);
    h = mix(h, app.locked as u32 | (app.settings.wide as u32) << 1);
    h = mix(h, app.settings.power as u32);
    h = mix(h, match app.settings.status_info {
        StatusInfo::Voltage => app.battery_cv() / 10,
        StatusInfo::Uptime => app.uptime_s() | 0x8000_0000,
    });
    h
}

fn main_key(app: &App) -> u32 {
    let mut h = mix(7, app.screen as u32);
    h = mix(h, app.settings.freq_hz);
    h = mix(h, app.settings.step_idx as u32);
    h = mix(h, app.menu_idx as u32 | (app.edit_val as u32) << 8 | (app.wx_idx as u32) << 16);
    h = mix(h, app.entry_len as u32);
    for &e in &app.entry {
        h = mix(h, e as u32);
    }
    h = mix(h, app.transmitting as u32 | (app.show_full_rx() as u32) << 1);
    if app.transmitting {
        h = mix(h, app.tx_remaining_s());
    }
    h = mix(h, app.msg.map(|m| m.as_ptr() as u32).unwrap_or(0));
    h
}

fn draw_freq_block<D: DrawTarget<Color = Rgb565>>(d: &mut D, app: &App) {
    let mut b: Buf<16> = Buf::new();
    if app.screen == Screen::Entry {
        for i in 0..6 {
            if i == 3 {
                b.ch(b'.');
            }
            if (i as u8) < app.entry_len {
                b.ch(b'0' + app.entry[i]);
            } else {
                b.ch(b'_');
            }
        }
    } else {
        b.freq(app.settings.freq_hz);
    }
    centered(d, b.as_str(), 40, &FONT_10X20, false);
    let mut l: Buf<24> = Buf::new();
    if app.screen == Screen::Entry {
        l.s("ENTER MHz");
    } else {
        l.s("VFO  FM  step ").s(app.edit_label(MenuItem::Step, app.settings.step_idx));
    }
    centered(d, l.as_str(), 22, &FONT_6X10, false);
}

fn draw_main<D: DrawTarget<Color = Rgb565>>(d: &mut D, app: &App) {
    fill(d, 0, MAIN_Y, W, MAIN_H, BG);
    match app.screen {
        Screen::Home | Screen::Entry => {
            if app.transmitting {
                centered(d, " TRANSMIT ", 22, &FONT_10X20, true);
                let mut b: Buf<16> = Buf::new();
                b.freq(app.settings.freq_hz);
                centered(d, b.as_str(), 50, &FONT_10X20, false);
                let mut t: Buf<16> = Buf::new();
                t.s("TOT ").u(app.tx_remaining_s(), 1).s("s");
                centered(d, t.as_str(), 78, &FONT_6X10, false);
            } else if app.show_full_rx() {
                centered(d, " RECEIVE ", 20, &FONT_10X20, true);
                let mut b: Buf<16> = Buf::new();
                b.freq(app.settings.freq_hz);
                centered(d, b.as_str(), 46, &FONT_10X20, false);
            } else {
                draw_freq_block(d, app);
            }
        }
        Screen::Menu => {
            small(d, "MENU", 2, MAIN_Y + 1, false);
            let mut pos: Buf<8> = Buf::new();
            pos.u(app.menu_idx as u32 + 1, 1).ch(b'/').u(MENU.len() as u32, 1);
            small_right(d, pos.as_str(), W - 2, MAIN_Y + 1, false);
            let n = MENU.len() as i32;
            let sel = app.menu_idx as i32;
            let top = (sel - MENU_ROWS + 1).clamp(0, (n - MENU_ROWS).max(0));
            for r in 0..MENU_ROWS.min(n) {
                let i = top + r;
                let item = MENU[i as usize];
                let y = MAIN_Y + 12 + r * ROW_H;
                let inv = i == sel;
                if inv {
                    fill(d, 0, y - 1, W, ROW_H, FG);
                }
                small(d, item.label(), 4, y, inv);
                let mut v: Buf<12> = Buf::new();
                value_text(app, item, app.item_value(item), &mut v);
                small_right(d, v.as_str(), W - 4, y, inv);
            }
        }
        Screen::Edit => {
            let item = MENU[app.menu_idx as usize];
            centered(d, item.label(), MAIN_Y + 8, &FONT_6X10, false);
            let mut v: Buf<12> = Buf::new();
            value_text(app, item, app.edit_val, &mut v);
            centered(d, v.as_str(), 50, &FONT_10X20, true);
            centered(d, "UP/DOWN change", 84, &FONT_6X10, false);
        }
        Screen::Weather => {
            small(d, "WEATHER (NOAA)", 2, MAIN_Y + 1, false);
            for (i, &f) in WX_FREQS.iter().enumerate() {
                let y = MAIN_Y + 13 + i as i32 * ROW_H;
                let inv = i as u8 == app.wx_idx;
                if inv {
                    fill(d, 0, y - 1, W, ROW_H, FG);
                }
                let mut b: Buf<20> = Buf::new();
                b.s("WX").u(i as u32 + 1, 1).s("  ").freq(f);
                small(d, b.as_str(), 4, y, inv);
            }
        }
        Screen::About => {
            centered(d, "MAREX 5RH", MAIN_Y + 6, &FONT_10X20, false);
            let mut a: Buf<24> = Buf::new();
            a.s("v").s(env!("CARGO_PKG_VERSION")).s(" ").s(env!("MAREX_GIT_REV"));
            centered(d, a.as_str(), 50, &FONT_6X10, false);
            let mut c: Buf<24> = Buf::new();
            c.s("RF chip ").hex16(app.chip_id);
            centered(d, c.as_str(), 64, &FONT_6X10, false);
            centered(d, if app.cal_ok { "Calibration found" } else { "No calibration!" }, 78, &FONT_6X10, !app.cal_ok);
            centered(d, "GPL-3.0", 92, &FONT_6X10, false);
        }
    }
    if let Some(m) = app.msg {
        let w = 6 * m.len() as i32 + 8;
        let x = (W - w) / 2;
        fill(d, x - 1, 89, w + 2, 14, FG);
        fill(d, x, 90, w, 12, BG);
        small(d, m, x + 4, 91, false);
    }
}

fn value_text(app: &App, item: MenuItem, v: u8, b: &mut Buf<12>) {
    match item {
        MenuItem::Squelch => {
            b.u(v as u32, 1);
        }
        MenuItem::Backlight => {
            let s = BACKLIGHT_CHOICES[v as usize % BACKLIGHT_CHOICES.len()];
            if s == 0 {
                b.s("Always");
            } else {
                b.u(s as u32, 1).s("s");
            }
        }
        MenuItem::Weather | MenuItem::About => {
            b.s(">");
        }
        MenuItem::Spectrum => {
            b.s("soon");
        }
        _ => {
            b.s(app.edit_label(item, v));
        }
    }
}

/// RSSI bar between the frequency and the footer (Home only).
fn draw_rssi<D: DrawTarget<Color = Rgb565>>(d: &mut D, app: &App, level: i32) {
    let y = 72;
    fill(d, 0, y, W, 30, BG);
    let x0 = 22;
    let bw = W - x0 - 6;
    fill(d, x0, y + 4, bw, 1, FG);
    // ticks for S1, S3, S5, S7, S9, +20, +40
    for k in 0..7 {
        let tx = x0 + k * bw / 6;
        fill(d, tx, y + 2, 1, 3, FG);
    }
    let filled = level * bw / 100;
    fill(d, x0, y + 7, filled, 8, FG);
    fill(d, x0 + filled, y + 7, bw - filled, 8, BG);
    small(d, "S", 6, y + 6, false);
    let dbm = app.rssi_dbm();
    let mut b: Buf<16> = Buf::new();
    let s = s_units(dbm);
    if s <= 9 {
        b.s("S").u(s as u32, 1);
    } else {
        b.s("S9+").u((s - 9) as u32 * 10, 1);
    }
    b.s("  ").i(dbm).s(" dBm");
    small(d, b.as_str(), x0, y + 18, false);
}

/// S-unit (S9 = -93 dBm, 6 dB per unit); above S9 returns 9 + tens of dB.
fn s_units(dbm: i32) -> i32 {
    if dbm >= -93 {
        9 + ((dbm + 93) / 10).min(6)
    } else {
        (9 - (-93 - dbm + 5) / 6).max(0)
    }
}

/// 0..100 bar position from dBm (-130 .. -50 dBm).
fn rssi_level(dbm: i32) -> i32 {
    ((dbm + 130) * 100 / 80).clamp(0, 100)
}

fn draw_footer<D: DrawTarget<Color = Rgb565>>(d: &mut D, app: &App) {
    fill(d, 0, FOOTER_Y - 1, W, 1, FG);
    fill(d, 0, FOOTER_Y, W, H - FOOTER_Y, BG);
    let s = match app.screen {
        Screen::Home => if app.locked { "Hold # to unlock" } else { "MENU  0-9 freq  * pwr" },
        Screen::Entry => "MENU ok  * del  EXIT",
        Screen::Menu => "UP/DN  MENU open  EXIT",
        Screen::Edit => "MENU save  EXIT cancel",
        Screen::Weather => "MENU tune  EXIT back",
        Screen::About => "EXIT back",
    };
    small(d, s, 2, FOOTER_Y + 2, false);
}

pub fn draw<D: DrawTarget<Color = Rgb565>>(d: &mut D, app: &App, st: &mut UiState) {
    if st.first {
        clear(d);
    }
    let sk = status_key(app);
    if st.first || sk != st.status {
        st.status = sk;
        draw_status(d, app);
    }
    let mk = main_key(app);
    let main_changed = st.first || mk != st.main;
    if main_changed {
        st.main = mk;
        draw_main(d, app);
    }
    let show_bar = matches!(app.screen, Screen::Home)
        && !app.transmitting
        && !app.show_full_rx()
        && app.msg.is_none();
    let full_bar = app.show_full_rx();
    if show_bar || full_bar {
        let lvl = rssi_level(app.rssi_dbm());
        // quantize to 2% steps to limit redraws
        let key = lvl / 2 * 2 + if full_bar { 1000 } else { 0 };
        if main_changed || key != st.rssi {
            st.rssi = key;
            draw_rssi(d, app, lvl);
        }
    } else {
        st.rssi = i32::MIN;
    }
    let fk = mix(app.screen as u32, app.locked as u32);
    if st.first || fk != st.footer {
        st.footer = fk;
        draw_footer(d, app);
    }
    st.first = false;
}
