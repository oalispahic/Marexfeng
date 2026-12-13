//! Renders every screen of the firmware UI with mock data into PPM files
//! (3x scale, like the design canvas). Run: `make preview`.

#[path = "../../../firmware/src/fmt.rs"]
#[allow(dead_code)]
mod fmt;
#[path = "../../../firmware/src/ui/mod.rs"]
#[allow(dead_code)]
mod ui;

use embedded_graphics::pixelcolor::raw::RawU16;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;
use fmt::Buf;
use ui::*;

struct Fb(Vec<Rgb565>);

impl OriginDimensions for Fb {
    fn size(&self) -> Size {
        Size::new(160, 128)
    }
}

impl DrawTarget for Fb {
    type Color = Rgb565;
    type Error = core::convert::Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<Rgb565>>>(&mut self, px: I) -> Result<(), Self::Error> {
        for Pixel(p, c) in px {
            if (0..160).contains(&p.x) && (0..128).contains(&p.y) {
                self.0[(p.y * 160 + p.x) as usize] = c;
            }
        }
        Ok(())
    }
    fn fill_contiguous<I: IntoIterator<Item = Rgb565>>(&mut self, a: &Rectangle, c: I) -> Result<(), Self::Error> {
        let pts = a.points();
        self.draw_iter(pts.zip(c).map(|(p, c)| Pixel(p, c)))
    }
}

#[derive(Clone)]
struct Mock {
    page: Page,
    theme: u8,
    menu: u8,
    list: u8, // 0 radio, 1 display, 2 weather, 3 info, 4 channels, 5 nor
    cur: u16,
    edit: u8, // 0 squelch, 1 theme
    edit_val: u8,
    entry: Option<&'static str>,
    rx: Option<u8>,
    toast: Option<&'static str>,
    torch: bool,
    uptime: bool,
}

impl Mock {
    fn new(page: Page) -> Self {
        Mock { page, theme: 0, menu: 0, list: 0, cur: 0, edit: 0, edit_val: 3, entry: None, rx: None, toast: None, torch: false, uptime: false }
    }
}

const RADIO: [(&str, &str); 9] = [("Squelch", "3"), ("Step", "12.5K"), ("TX power", "LOW"), ("Bandwidth", "NARROW"), ("RX tone", "OFF"), ("TX tone", "88.5"), ("Shift", "-"), ("Offset", "0.600"), ("Key beep", "ON")];
const DISPLAY: [(&str, &str); 4] = [("Backlight", "GREEN"), ("RX view", "BAR"), ("Status bar", "VOLT"), ("Light time", "15S")];
const CH: [(&str, u32); 11] = [("CALL-2M", 145_500_000), ("RPT-HILL", 145_600_000), ("APRS", 144_800_000), ("SIMPLEX-2", 145_525_000), ("UHF CALL", 433_500_000), ("RPT-70CM", 438_725_000), ("PMR 1", 446_006_250), ("PMR 2", 446_018_750), ("1.25M CALL", 223_500_000), ("MARINE 16", 156_800_000), ("", 145_350_000)];
const WX: [u32; 7] = [162_550_000, 162_400_000, 162_475_000, 162_425_000, 162_450_000, 162_500_000, 162_525_000];

impl Src for Mock {
    fn theme(&self) -> u8 { self.theme }
    fn page(&self) -> Page { self.page }
    fn status(&self) -> Status {
        let mut info: Buf<10> = Buf::new();
        info.s(if self.uptime { "1:02:03" } else { "8.1V" });
        Status { sig: if self.page == Page::Tx { 4 } else if self.rx.is_some() { 3 } else { 0 }, power: 0, monitor: false, torch: self.torch, locked: false, batt: 3, info }
    }
    fn softkeys(&self) -> [&'static str; 3] {
        match self.page {
            Page::Home if self.entry.is_some() => ["ENTER", "* DEL", "CLEAR"],
            Page::Home => ["MENU", "TUNE", ""],
            Page::Menu => ["SELECT", "UP/DN", "BACK"],
            Page::List if self.list == 2 => ["TUNE", "UP/DN", "BACK"],
            Page::List if self.list == 3 => ["", "", "BACK"],
            Page::List => ["EDIT", "UP/DN", "BACK"],
            Page::Edit => ["SAVE", "CHANGE", "CANCEL"],
            Page::Rx => ["", "SQL OPEN", ""],
            Page::Tx => ["", "RELEASE PTT", ""],
            Page::Scan => ["PAUSE", "DIRECTION", "STOP"],
            Page::Fm => ["PRESET", "*/# SEEK", "EXIT"],
            Page::Dtmf => ["SEND", "", "CLEAR"],
            Page::Timer => ["STOP", "* LAP", "RESET"],
            Page::Spectrum => ["TUNE", "*/# SPAN", "BACK"],
        }
    }
    fn toast(&self) -> Option<&'static str> { self.toast }
    fn vfo(&self, i: u8) -> Vfo {
        let entry = if i == 0 { self.entry.map(|e| { let mut b: Buf<8> = Buf::new(); b.s(e); b }) } else { None };
        let mut name: Buf<12> = Buf::new();
        let mut mode: Buf<8> = Buf::new();
        let mut tone: Buf<12> = Buf::new();
        let mut shift: Buf<8> = Buf::new();
        if i == 0 {
            name.s("RPT-HILL"); mode.s("CH 002"); tone.s("88.5"); shift.s("-0.600");
        } else {
            name.s("70CM"); mode.s("VFO");
        }
        Vfo {
            side: ["A", "B"][i as usize], active: i == 0, hz: [145_600_000, 433_500_000][i as usize], entry,
            name, mode, power: [2, 0][i as usize], wide: i == 0, step: ["", "12.5K"][i as usize], tone, shift,
            meter: if i == 0 { self.rx } else { None },
        }
    }
    fn menu_idx(&self) -> u8 { self.menu }
    fn list(&self) -> ListInfo {
        match self.list {
            0 => ListInfo { title: "RADIO SET", right: Buf::new(), len: 9, cur: self.cur, num_w: 16 },
            1 => ListInfo { title: "DISPLAY", right: Buf::new(), len: 4, cur: self.cur, num_w: 16 },
            2 => ListInfo { title: "WEATHER", right: Buf::new(), len: 7, cur: self.cur, num_w: 24 },
            4 => ListInfo { title: "CHANNELS", right: Buf::new(), len: 12, cur: self.cur, num_w: 24 },
            5 => { let mut r: Buf<12> = Buf::new(); r.s("@00F000"); ListInfo { title: "NOR", right: r, len: 7, cur: NO_CUR, num_w: 0 } }
            _ => ListInfo { title: "INFO", right: Buf::new(), len: 7, cur: NO_CUR, num_w: 0 },
        }
    }
    fn row(&self, i: u16) -> Row {
        let mut r = Row::default();
        match self.list {
            0 | 1 => {
                let (l, v) = if self.list == 0 { RADIO[i as usize] } else { DISPLAY[i as usize] };
                r.num.u(i as u32 + 1, 2); r.label.s(l); r.val.s(v);
            }
            2 => {
                let f = WX[i as usize];
                r.num.s("WX").u(i as u32 + 1, 1);
                r.label.u(f / 1_000_000, 3).ch(b'.').u((f / 1000) % 1000, 3).s(" MHz");
                if i == 0 { r.val.s("TUNED"); }
            }
            4 => {
                if i == 0 { r.num.s("+"); r.label.s("Store A here"); return r; }
                let (n, f) = CH[(i as usize - 1) % 11];
                r.num.u(i as u32, 3); r.label.s(if n.is_empty() { "2M" } else { n });
                r.val.u(f / 1_000_000, 3).ch(b'.').u((f / 1000) % 1000, 3);
            }
            5 => {
                let a = 0xF000 + i as u32 * 4;
                r.label.s("00F0").u(a % 256 / 16, 1).s(["0","4","8","C"][(i % 4) as usize]);
                r.val.s(["DC DC DC C8", "DC DC DC DC", "DC DC DC D2", "D2 00 00 00", "DC DC DC DC", "DC DC DC DC", "DC DC DC DC"][i as usize]);
            }
            _ => {
                let (l, v) = [("Model", "UV-5RH"), ("Firmware", "0.3.0"), ("Build", "a1b2c3d"), ("RF chip", "4829"), ("Calibration", "OK"), ("Battery", "8.12V"), ("Uptime", "0:12:03")][i as usize];
                r.label.s(l); r.val.s(v);
            }
        }
        r
    }
    fn edit(&self) -> EditInfo {
        let mut val: Buf<12> = Buf::new();
        if self.edit == 0 {
            val.u(self.edit_val as u32, 1);
            EditInfo { num: 1, code: "SQL", name: "Squelch level", val, desc: "Mutes noise until a signal opens it", n: 10, cur: self.edit_val }
        } else {
            val.s(theme::THEME_NAMES[self.edit_val as usize]);
            EditInfo { num: 1, code: "THEME", name: "Backlight colour", val, desc: "Screen tint, like an LCD backlight", n: 8, cur: self.edit_val }
        }
    }
    fn rx(&self) -> RxInfo { RxInfo { side: "A", hz: 145_500_000, name: "2M", segs: 10, dbm: -85, monitor: false } }
    fn tx(&self) -> TxInfo { TxInfo { side: "A", hz: 145_500_000, name: "2M", power: 0, elapsed_s: 12, tot_s: 180 } }
    fn scan(&self) -> ScanInfo { ScanInfo { hz: 145_312_500, ch: None, status: "SCANNING 12.5K", lo_hz: 144_000_000, hi_hz: 146_000_000, up: true, hits: [145_500_000, 144_800_000, 0], nhits: 2 } }
    fn fm(&self) -> FmInfo { FmInfo { f: 985, presets: [889, 924, 985, 1042], preset: 2 } }
    fn dtmf(&self) -> Buf<16> { let mut b: Buf<16> = Buf::new(); b.s("*123#"); b }
    fn timer(&self) -> TimerInfo { TimerInfo { ms: 12_400, running: true, laps: [9_800, 5_100], nlaps: 2 } }
    fn spectrum(&self) -> SpecInfo {
        let mut l = [0u8; 40];
        for k in 0..40 { l[k] = (8 + (k * 7 % 5) * 2) as u8; }
        l[20] = 60; l[19] = 30; l[21] = 28; l[31] = 40;
        SpecInfo { center_hz: 145_500_000, step_hz: 12_500, levels: l }
    }
}

fn save(name: &str, m: &Mock) {
    let mut fb = Fb(vec![Rgb565::BLACK; 160 * 128]);
    let mut st = UiState::new();
    ui::draw(&mut fb, m, &mut st);
    // second frame must be a no-op redraw; draw it too to exercise the cache
    ui::draw(&mut fb, m, &mut st);
    let s = 3;
    let mut out = format!("P6\n{} {}\n255\n", 160 * s, 128 * s).into_bytes();
    for y in 0..128 * s {
        for x in 0..160 * s {
            let c = fb.0[(y / s) * 160 + x / s];
            let v = RawU16::from(c).into_inner();
            let (r, g, b) = ((v >> 11) & 31, (v >> 5) & 63, v & 31);
            out.extend_from_slice(&[(r * 255 / 31) as u8, (g * 255 / 63) as u8, (b * 255 / 31) as u8]);
        }
    }
    let dir = std::env::args().nth(1).unwrap_or_else(|| "preview".into());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
}

fn main() {
    let home = Mock::new(Page::Home);
    save("01_home", &home);
    save("02_home_entry", &Mock { entry: Some("4335"), ..home.clone() });
    save("03_home_rx_bar", &Mock { rx: Some(7), ..home.clone() });
    save("04_menu_p1", &Mock { menu: 2, ..Mock::new(Page::Menu) });
    save("05_menu_p2", &Mock { menu: 9, ..Mock::new(Page::Menu) });
    save("06_menu_p3", &Mock { menu: 12, ..Mock::new(Page::Menu) });
    save("07_radio_set", &Mock { list: 0, cur: 2, ..Mock::new(Page::List) });
    save("08_display", &Mock { list: 1, cur: 0, ..Mock::new(Page::List) });
    save("09_edit_sql", &Mock { edit: 0, edit_val: 3, ..Mock::new(Page::Edit) });
    save("10_edit_theme", &Mock { edit: 1, edit_val: 1, theme: 1, ..Mock::new(Page::Edit) });
    save("11_weather", &Mock { list: 2, cur: 0, ..Mock::new(Page::List) });
    save("12_info", &Mock { list: 3, ..Mock::new(Page::List) });
    save("13_rx_full", &Mock { rx: Some(10), ..Mock::new(Page::Rx) });
    save("14_tx", &Mock::new(Page::Tx));
    save("15_toast", &Mock { toast: Some("FREQ COPY: NOT YET"), menu: 3, ..Mock::new(Page::Menu) });
    save("16_channels", &Mock { list: 4, cur: 2, ..Mock::new(Page::List) });
    save("17_scan", &Mock::new(Page::Scan));
    save("18_fm", &Mock::new(Page::Fm));
    save("19_dtmf", &Mock::new(Page::Dtmf));
    save("20_timer", &Mock::new(Page::Timer));
    save("21_spectrum", &Mock::new(Page::Spectrum));
    save("22_nor", &Mock { list: 5, ..Mock::new(Page::List) });
    for t in 1..8u8 {
        save(&format!("3{t}_home_theme{t}"), &Mock { theme: t, uptime: t == 7, torch: t == 7, ..home.clone() });
    }
}
