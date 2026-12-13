//! Marex UI, drawn to match Omar's monochrome design (Screen.dc.html).
//! The design canvas is 480x384 = 3x this 160x128 panel, so every design
//! measurement is divided by 3 here.
//!
//! The UI only reads a `Src` (implemented by the app on the radio and by a
//! mock in tools/ui-preview), so screens can be rendered on a PC.
//!
//! Redraw: each region is first "drawn" into a hashing target; it is only
//! drawn to the panel when its hash changed since the last frame.

pub mod font;
mod glyphs;
mod icons;
pub mod theme;

use core::convert::Infallible;

use embedded_graphics::pixelcolor::raw::RawU16;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{
    PrimitiveStyleBuilder, Rectangle, RoundedRectangle,
};

use crate::fmt::Buf;
use font::{text, text_center, text_right};
pub use glyphs::{BIG, SILK, VT};
use theme::{palette, Palette};

pub const W: i32 = 160;
pub const H: i32 = 128;
const STATUS_H: i32 = 12; // 36 px in the design, incl. 3 px rule
const TITLE_Y: i32 = 14;
const TITLE_H: i32 = 11;
const FOOT_Y: i32 = 116; // rule; softkeys below
const BODY_Y: i32 = TITLE_Y + TITLE_H; // first row under a title

// ---------------------------------------------------------------------------
// What the UI needs from the app.

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Menu,
    List,
    Edit,
    Rx,
    Tx,
    Scan,
    Fm,
    Dtmf,
    Timer,
    Spectrum,
}

pub struct Status {
    /// Signal bars 0..=4.
    pub sig: u8,
    /// 0 = L, 1 = M, 2 = H.
    pub power: u8,
    pub monitor: bool,
    pub torch: bool,
    pub locked: bool,
    /// 0..=4 battery segments.
    pub batt: u8,
    /// Voltage ("8.1V") or uptime ("1:02:03").
    pub info: Buf<10>,
}

pub struct Vfo {
    pub side: &'static str,
    pub active: bool,
    pub hz: u32,
    /// Digits typed so far when entering a frequency on this side.
    pub entry: Option<Buf<8>>,
    /// Band name, or the channel name.
    pub name: Buf<12>,
    /// "VFO" or "CH 012".
    pub mode: Buf<8>,
    pub power: u8,
    pub wide: bool,
    /// Step tag ("12.5K") in VFO mode; empty in channel mode.
    pub step: &'static str,
    /// Tone tag ("88.5", "D023N"), empty when off.
    pub tone: Buf<12>,
    /// Shift tag ("+0.600"), empty for simplex.
    pub shift: Buf<8>,
    /// Some(S-meter segments 0..=15) while receiving with the RSSI bar view.
    pub meter: Option<u8>,
}

#[derive(Default)]
pub struct Row {
    pub num: Buf<4>,
    pub label: Buf<20>,
    pub val: Buf<12>,
}

pub struct ListInfo {
    pub title: &'static str,
    /// Right side of the title when the list has no cursor (e.g. an address).
    pub right: Buf<12>,
    pub len: u16,
    /// Selected row, or NO_CUR for a read-only list.
    pub cur: u16,
    /// Width of the number column in pixels (0 = none).
    pub num_w: u8,
}

pub const NO_CUR: u16 = 0xFFFF;

pub struct ScanInfo {
    pub hz: u32,
    pub ch: Option<u16>,
    pub status: &'static str,
    pub lo_hz: u32,
    pub hi_hz: u32,
    pub up: bool,
    pub hits: [u32; 3],
    pub nhits: u8,
}

pub struct FmInfo {
    /// 0.1 MHz units.
    pub f: u16,
    pub presets: [u16; 4],
    pub preset: u8,
}

pub struct TimerInfo {
    pub ms: u32,
    pub running: bool,
    pub laps: [u32; 2],
    pub nlaps: u8,
}

pub struct SpecInfo {
    pub center_hz: u32,
    pub step_hz: u32,
    /// 0..=80 per bin (dB above -130 dBm).
    pub levels: [u8; 40],
}

pub struct EditInfo {
    pub num: u8,
    pub code: &'static str,
    pub name: &'static str,
    pub val: Buf<12>,
    pub desc: &'static str,
    pub n: u8,
    pub cur: u8,
}

pub struct RxInfo {
    pub side: &'static str,
    pub hz: u32,
    pub name: &'static str,
    pub segs: u8,
    pub dbm: i32,
    pub monitor: bool,
}

pub struct TxInfo {
    pub side: &'static str,
    pub hz: u32,
    pub name: &'static str,
    pub power: u8,
    pub elapsed_s: u32,
    pub tot_s: u32,
}

pub trait Src {
    fn theme(&self) -> u8;
    fn page(&self) -> Page;
    fn status(&self) -> Status;
    fn softkeys(&self) -> [&'static str; 3];
    fn toast(&self) -> Option<&'static str>;
    fn vfo(&self, i: u8) -> Vfo;
    fn menu_idx(&self) -> u8;
    fn list(&self) -> ListInfo;
    fn row(&self, i: u16) -> Row;
    fn edit(&self) -> EditInfo;
    fn rx(&self) -> RxInfo;
    fn tx(&self) -> TxInfo;
    fn scan(&self) -> ScanInfo;
    fn fm(&self) -> FmInfo;
    fn dtmf(&self) -> Buf<16>;
    fn timer(&self) -> TimerInfo;
    fn spectrum(&self) -> SpecInfo;
}

/// Menu entries in the design's order (+ SPECTRUM, which Omar asked for).
pub const MENU: [&str; 13] = [
    "CHANNEL", "SCAN", "RADIO", "DISPLAY", "FM", "WEATHER", "COPY", "DTMF", "TIMER", "INFO", "DEV",
    "TORCH", "SPECTRUM",
];
pub const MENU_PAGE: u8 = 6;

// ---------------------------------------------------------------------------
// Primitives.

fn fill<D: DrawTarget<Color = Rgb565> + ?Sized>(d: &mut D, x: i32, y: i32, w: i32, h: i32, c: Rgb565) {
    if w > 0 && h > 0 {
        d.fill_solid(&Rectangle::new(Point::new(x, y), Size::new(w as u32, h as u32)), c).ok();
    }
}

/// Rounded box with a 1 px border (the design's 3 px border, radius 6).
fn rbox<D: DrawTarget<Color = Rgb565> + ?Sized>(
    d: &mut D, x: i32, y: i32, w: i32, h: i32, r: u32, border: Option<Rgb565>, inside: Rgb565,
) {
    let mut st = PrimitiveStyleBuilder::new().fill_color(inside);
    if let Some(b) = border {
        st = st.stroke_color(b).stroke_width(1);
    }
    RoundedRectangle::with_equal_corners(
        Rectangle::new(Point::new(x, y), Size::new(w as u32, h as u32)),
        Size::new(r, r),
    )
    .into_styled(st.build())
    .draw(&mut Fwd(d))
    .ok();
}

/// 1-bit sprite, rows MSB-first, `w` <= 16.
fn sprite<D: DrawTarget<Color = Rgb565> + ?Sized>(
    d: &mut D, rows: &[u16], w: i32, x: i32, y: i32, fg: Rgb565, bg: Rgb565,
) {
    let h = rows.len() as u32;
    let area = Rectangle::new(Point::new(x, y), Size::new(w as u32, h));
    let it = rows
        .iter()
        .flat_map(move |r| (0..w).map(move |c| if r & (0x8000 >> c) != 0 { fg } else { bg }));
    d.fill_contiguous(&area, it).ok();
}

/// Silkscreen tag box (2 px border in the design): 9 px tall.
fn tag<D: DrawTarget<Color = Rgb565> + ?Sized>(
    d: &mut D, s: &str, x: i32, y: i32, border: Rgb565, fg: Rgb565, inside: Rgb565,
) -> i32 {
    let w = SILK.width(s) + 4;
    rbox(d, x, y, w, 9, 1, Some(border), inside);
    text(d, &SILK, s, x + 2, y + 1, fg, inside);
    x + w
}

/// "145.500" + "00" (10 Hz digits), as the design splits a frequency.
fn freq_parts(hz: u32) -> (Buf<10>, Buf<4>) {
    let mut big: Buf<10> = Buf::new();
    let mhz = hz / 1_000_000;
    let khz = (hz / 1000) % 1000;
    big.u(mhz, 3).ch(b'.').u(khz, 3);
    let mut small: Buf<4> = Buf::new();
    small.u((hz % 1000) / 10, 2);
    (big, small)
}

/// Big frequency with small 10 Hz digits, right edge at `right`.
fn big_freq<D: DrawTarget<Color = Rgb565> + ?Sized>(
    d: &mut D, hz: u32, right: i32, y: i32, fg: Rgb565, bg: Rgb565,
) {
    let (b, s) = freq_parts(hz);
    let sw = VT.width(s.as_str());
    // small digits sit on the big digits' baseline
    text(d, &VT, s.as_str(), right - sw, y + 6, fg, bg);
    fill(d, right - sw, y, sw, 6, bg);
    fill(d, right - sw - 1, y, 1, BIG.h as i32, bg);
    text_right(d, &BIG, b.as_str(), right - sw - 1, y, fg, bg);
}

fn big_freq_center<D: DrawTarget<Color = Rgb565> + ?Sized>(
    d: &mut D, hz: u32, cx: i32, y: i32, fg: Rgb565, bg: Rgb565,
) {
    let (b, s) = freq_parts(hz);
    let w = BIG.width(b.as_str()) + 1 + VT.width(s.as_str());
    big_freq(d, hz, cx - w / 2 + w, y, fg, bg);
}

// ---------------------------------------------------------------------------
// Redraw bookkeeping.

struct Hasher(u32);

impl Hasher {
    fn mix(&mut self, v: u32) {
        self.0 = (self.0 ^ v).wrapping_mul(0x0100_0193);
    }
}

impl OriginDimensions for Hasher {
    fn size(&self) -> Size {
        Size::new(W as u32, H as u32)
    }
}

impl DrawTarget for Hasher {
    type Color = Rgb565;
    type Error = Infallible;

    fn draw_iter<I: IntoIterator<Item = Pixel<Rgb565>>>(&mut self, px: I) -> Result<(), Infallible> {
        for Pixel(p, c) in px {
            self.mix((p.x as u32) | ((p.y as u32) << 8));
            self.mix(RawU16::from(c).into_inner() as u32);
        }
        Ok(())
    }

    fn fill_contiguous<I: IntoIterator<Item = Rgb565>>(&mut self, a: &Rectangle, c: I) -> Result<(), Infallible> {
        self.mix((a.top_left.x as u32) | ((a.top_left.y as u32) << 8) | (a.size.width << 16));
        for c in c {
            self.mix(RawU16::from(c).into_inner() as u32);
        }
        Ok(())
    }

    fn fill_solid(&mut self, a: &Rectangle, c: Rgb565) -> Result<(), Infallible> {
        self.mix((a.top_left.x as u32) | ((a.top_left.y as u32) << 8));
        self.mix(a.size.width | (a.size.height << 8) | ((RawU16::from(c).into_inner() as u32) << 16));
        Ok(())
    }
}

const PARTS: usize = 12;

pub struct UiState {
    page: Option<Page>,
    theme: u8,
    status: u32,
    title: u32,
    foot: u32,
    toast: u32,
    parts: [u32; PARTS],
}

impl UiState {
    pub const fn new() -> Self {
        UiState { page: None, theme: 0xFF, status: 0, title: 0, foot: 0, toast: 0, parts: [0; PARTS] }
    }
}

/// Draw `f` only if what it would draw changed.
fn region<D, F>(d: &mut D, key: &mut u32, f: F)
where
    D: DrawTarget<Color = Rgb565>,
    F: Fn(&mut T),
{
    let mut h = Hasher(0x811C_9DC5);
    f(&mut h as &mut T);
    if h.0 != *key {
        *key = h.0;
        let mut w = Wrap(d);
        f(&mut w as &mut T);
    }
}

/// Like `region`, but nothing inside `mask` reaches the panel.
fn region_masked<D, F>(d: &mut D, key: &mut u32, mask: Option<Rectangle>, f: F)
where
    D: DrawTarget<Color = Rgb565>,
    F: Fn(&mut T),
{
    let Some(m) = mask else {
        return region(d, key, f);
    };
    let mut h = Hasher(0x811C_9DC5);
    f(&mut h as &mut T);
    if h.0 != *key {
        *key = h.0;
        let mut w = Masked(d, m);
        f(&mut w as &mut T);
    }
}

struct Masked<'a, D: ?Sized>(&'a mut D, Rectangle);

impl<D: DrawTarget<Color = Rgb565> + ?Sized> DrawTargetRgb for Masked<'_, D> {
    fn fill_solid_(&mut self, a: &Rectangle, c: Rgb565) {
        if a.intersection(&self.1).is_zero_sized() {
            self.0.fill_solid(a, c).ok();
        } else {
            let m = self.1;
            self.0.draw_iter(a.points().filter(|p| !m.contains(*p)).map(|p| Pixel(p, c))).ok();
        }
    }
    fn fill_contiguous_(&mut self, a: &Rectangle, c: &mut dyn Iterator<Item = Rgb565>) {
        if a.intersection(&self.1).is_zero_sized() {
            self.0.fill_contiguous(a, c).ok();
        } else {
            let m = self.1;
            self.0.draw_iter(a.points().zip(c).filter(|(p, _)| !m.contains(*p)).map(|(p, c)| Pixel(p, c))).ok();
        }
    }
    fn draw_iter_(&mut self, px: &mut dyn Iterator<Item = Pixel<Rgb565>>) {
        let m = self.1;
        self.0.draw_iter(px.filter(|Pixel(p, _)| !m.contains(*p))).ok();
    }
}

/// Object-safe wrapper so region closures take one concrete target type.
pub trait DrawTargetRgb {
    fn fill_solid_(&mut self, a: &Rectangle, c: Rgb565);
    fn fill_contiguous_(&mut self, a: &Rectangle, c: &mut dyn Iterator<Item = Rgb565>);
    fn draw_iter_(&mut self, p: &mut dyn Iterator<Item = Pixel<Rgb565>>);
}

struct Wrap<'a, D: ?Sized>(&'a mut D);

/// Sized forwarder so embedded-graphics primitives can draw into `?Sized` targets.
struct Fwd<'a, D: ?Sized>(&'a mut D);

impl<D: DrawTarget<Color = Rgb565> + ?Sized> Dimensions for Fwd<'_, D> {
    fn bounding_box(&self) -> Rectangle {
        Rectangle::new(Point::zero(), Size::new(W as u32, H as u32))
    }
}

impl<D: DrawTarget<Color = Rgb565> + ?Sized> DrawTarget for Fwd<'_, D> {
    type Color = Rgb565;
    type Error = Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<Rgb565>>>(&mut self, px: I) -> Result<(), Infallible> {
        self.0.draw_iter(px).ok();
        Ok(())
    }
    fn fill_contiguous<I: IntoIterator<Item = Rgb565>>(&mut self, a: &Rectangle, c: I) -> Result<(), Infallible> {
        self.0.fill_contiguous(a, c).ok();
        Ok(())
    }
    fn fill_solid(&mut self, a: &Rectangle, c: Rgb565) -> Result<(), Infallible> {
        self.0.fill_solid(a, c).ok();
        Ok(())
    }
}

impl<D: DrawTarget<Color = Rgb565> + ?Sized> DrawTargetRgb for Wrap<'_, D> {
    fn fill_solid_(&mut self, a: &Rectangle, c: Rgb565) {
        self.0.fill_solid(a, c).ok();
    }
    fn fill_contiguous_(&mut self, a: &Rectangle, c: &mut dyn Iterator<Item = Rgb565>) {
        self.0.fill_contiguous(a, c).ok();
    }
    fn draw_iter_(&mut self, p: &mut dyn Iterator<Item = Pixel<Rgb565>>) {
        self.0.draw_iter(p).ok();
    }
}

impl DrawTargetRgb for Hasher {
    fn fill_solid_(&mut self, a: &Rectangle, c: Rgb565) {
        self.fill_solid(a, c).ok();
    }
    fn fill_contiguous_(&mut self, a: &Rectangle, c: &mut dyn Iterator<Item = Rgb565>) {
        self.fill_contiguous(a, c).ok();
    }
    fn draw_iter_(&mut self, p: &mut dyn Iterator<Item = Pixel<Rgb565>>) {
        self.draw_iter(p).ok();
    }
}

impl Dimensions for dyn DrawTargetRgb + '_ {
    fn bounding_box(&self) -> Rectangle {
        Rectangle::new(Point::zero(), Size::new(W as u32, H as u32))
    }
}

impl DrawTarget for dyn DrawTargetRgb + '_ {
    type Color = Rgb565;
    type Error = Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<Rgb565>>>(&mut self, px: I) -> Result<(), Infallible> {
        self.draw_iter_(&mut px.into_iter());
        Ok(())
    }
    fn fill_contiguous<I: IntoIterator<Item = Rgb565>>(&mut self, a: &Rectangle, c: I) -> Result<(), Infallible> {
        self.fill_contiguous_(a, &mut c.into_iter());
        Ok(())
    }
    fn fill_solid(&mut self, a: &Rectangle, c: Rgb565) -> Result<(), Infallible> {
        self.fill_solid_(a, c);
        Ok(())
    }
}

type T<'a> = dyn DrawTargetRgb + 'a;

// ---------------------------------------------------------------------------
// Frame.

pub fn draw<D: DrawTarget<Color = Rgb565>, S: Src>(d: &mut D, s: &S, st: &mut UiState) {
    let page = s.page();
    let th = s.theme();
    let p = palette(th);
    if st.page != Some(page) || st.theme != th {
        fill(d, 0, 0, W, H, p.bg);
        *st = UiState::new();
        st.page = Some(page);
        st.theme = th;
    }

    region(d, &mut st.status, |t| draw_status(t, &p, &s.status()));
    region(d, &mut st.title, |t| draw_title(t, &p, s, page));

    // The toast floats over the body. Body parts are drawn with the toast's
    // rectangle masked out, so they can never paint over it (no flicker).
    let toast = s.toast();
    let mut th_ = Hasher(1);
    if let Some(m) = toast {
        for b in m.bytes() {
            th_.mix(b as u32);
        }
    }
    let changed = th_.0 != st.toast;
    st.toast = th_.0;
    if changed && toast.is_none() {
        // gone: clear its box, then let every body part repaint
        fill(d, TOAST.0 - 1, TOAST.1 - 1, TOAST.2 + 2, TOAST.3 + 2, p.bg);
        st.parts = [0; PARTS];
    }
    let mask = toast.map(|_| {
        Rectangle::new(Point::new(TOAST.0 - 1, TOAST.1 - 1), Size::new(TOAST.2 as u32 + 2, TOAST.3 as u32 + 2))
    });
    for i in 0..parts(page) {
        region_masked(d, &mut st.parts[i], mask, |t| draw_part(t, &p, s, page, i));
    }
    if let (true, Some(m)) = (changed, toast) {
        let mut w = Wrap(d);
        draw_toast(&mut w as &mut T, &p, m);
    }
    region(d, &mut st.foot, |t| draw_foot(t, &p, &s.softkeys()));
}

fn parts(page: Page) -> usize {
    match page {
        Page::Home => 2,
        Page::Menu => MENU_PAGE as usize,
        Page::List => 8,
        Page::Edit => 1,
        Page::Rx => 3,
        Page::Tx => 4,
        Page::Scan => 3,
        Page::Fm => 3,
        Page::Dtmf => 1,
        Page::Timer => 2,
        Page::Spectrum => 2,
    }
    .min(PARTS)
}

fn draw_part<S: Src>(t: &mut T, p: &Palette, s: &S, page: Page, i: usize) {
    match page {
        Page::Home => draw_vfo(t, p, &s.vfo(i as u8), i as i32),
        Page::Menu => draw_tile(t, p, s.menu_idx(), i as u8),
        Page::List => draw_list_part(t, p, s, i),
        Page::Edit => draw_edit(t, p, &s.edit()),
        Page::Rx => draw_rx(t, p, &s.rx(), i),
        Page::Tx => draw_tx(t, p, &s.tx(), i),
        Page::Scan => draw_scan(t, p, &s.scan(), i),
        Page::Fm => draw_fm(t, p, &s.fm(), i),
        Page::Dtmf => draw_dtmf(t, p, &s.dtmf()),
        Page::Timer => draw_timer(t, p, &s.timer(), i),
        Page::Spectrum => draw_spec(t, p, &s.spectrum(), i),
    }
}

// ---------------------------------------------------------------------------
// Chrome: status bar, title pill, softkeys, toast.

const LOCK: [u16; 8] = [0x3800, 0x4400, 0x4400, 0xFE00, 0xFE00, 0xFE00, 0xFE00, 0xFE00];
const BOLT: [u16; 8] = [0x1800, 0x2000, 0x4000, 0xF800, 0x1000, 0x2000, 0x4000, 0x8000];

fn draw_status(t: &mut T, p: &Palette, st: &Status) {
    fill(t, 0, 0, W, STATUS_H - 1, p.bg);
    fill(t, 0, STATUS_H - 1, W, 1, p.ink);
    // signal bars: design viewBox 11x8
    for i in 0..4 {
        let h = 2 + 2 * i;
        let c = if st.sig as i32 > i { p.ink } else { p.soft };
        fill(t, 3 + 3 * i, 2 + 8 - h, 2, h, c);
    }
    let pw = ["L", "M", "H"][st.power as usize % 3];
    let mut x = tag(t, pw, 17, 1, p.ink, p.bg, p.ink) + 2;
    if st.monitor {
        x = tag(t, "MON", x, 1, p.ink, p.ink, p.bg) + 2;
    }
    if st.torch {
        tag(t, "TORCH", x, 1, p.ink, p.ink, p.bg);
    }
    // right: [lock] battery bolt info
    let info = st.info.as_str();
    let right = W - 3;
    let tx = right - SILK.width(info);
    text(t, &SILK, info, tx, 2, p.ink, p.bg);
    sprite(t, &BOLT, 5, tx - 6, 2, p.ink, p.bg);
    let bx = tx - 6 - 16;
    // battery 14x8: outline 12x8 + nub
    rbox(t, bx, 2, 12, 8, 0, Some(p.ink), p.bg);
    fill(t, bx + 12, 4, 2, 4, p.ink);
    for i in 0..3 {
        if (st.batt as i32) > i {
            fill(t, bx + 2 + 3 * i, 4, 2, 4, p.ink);
        }
    }
    if st.locked {
        sprite(t, &LOCK, 7, bx - 10, 2, p.ink, p.bg);
    }
}

fn draw_title<S: Src>(t: &mut T, p: &Palette, s: &S, page: Page) {
    let mut l: Buf<12> = Buf::new();
    let mut c: Buf<16> = Buf::new();
    let mut r: Buf<12> = Buf::new();
    match page {
        Page::Home | Page::Tx => return,
        Page::Menu => {
            let pages = (MENU.len() as u8 + MENU_PAGE - 1) / MENU_PAGE;
            c.s("MENU");
            r.u((s.menu_idx() / MENU_PAGE) as u32 + 1, 1).ch(b'/').u(pages as u32, 1);
        }
        Page::List => {
            let li = s.list();
            c.s(li.title);
            if li.cur != NO_CUR {
                let w = if li.len > 99 { 3 } else { 2 };
                r.u(li.cur as u32 + 1, w).ch(b'/').u(li.len as u32, w);
            } else {
                r.s(li.right.as_str());
            }
        }
        Page::Scan => {
            let sc = s.scan();
            l.s(if sc.ch.is_some() { "MR" } else { "VFO" });
            c.s("SCAN");
            r.s(if sc.up { "UP" } else { "DOWN" });
        }
        Page::Fm => {
            let f = s.fm();
            c.s("FM RADIO");
            if f.presets[f.preset as usize % 4] == f.f {
                r.ch(b'P').u(f.preset as u32 + 1, 1);
            }
        }
        Page::Dtmf => {
            c.s("DTMF");
            r.u(s.dtmf().as_str().len() as u32, 1).s("/16");
        }
        Page::Timer => {
            c.s("STOPWATCH");
        }
        Page::Spectrum => {
            let sp = s.spectrum();
            c.s("SPECTRUM");
            let k = sp.step_hz / 10;
            r.u(k / 100, 1);
            if k % 100 != 0 {
                r.ch(b'.').u(k % 100 / 10, 1);
                if k % 10 != 0 {
                    r.u(k % 10, 1);
                }
            }
            r.s("K");
        }
        Page::Edit => {
            let e = s.edit();
            c.u(e.num as u32, 2).ch(b' ').s(e.code);
            r.u(e.cur as u32 + 1, 1).ch(b'/').u(e.n as u32, 1);
        }
        Page::Rx => {
            let rx = s.rx();
            l.s(rx.side);
            c.s("RECEIVE");
            if rx.monitor {
                r.s("MONITOR");
            }
        }
    }
    rbox(t, 3, TITLE_Y, W - 6, TITLE_H, 2, None, p.ink);
    text(t, &SILK, l.as_str(), 7, TITLE_Y + 2, p.bg, p.ink);
    text_center(t, &SILK, c.as_str(), W / 2, TITLE_Y + 2, p.bg, p.ink);
    text_right(t, &SILK, r.as_str(), W - 7, TITLE_Y + 2, p.bg, p.ink);
}

fn draw_foot(t: &mut T, p: &Palette, k: &[&str; 3]) {
    fill(t, 0, FOOT_Y, W, 1, p.ink);
    fill(t, 0, FOOT_Y + 1, W, H - FOOT_Y - 1, p.bg);
    let y = FOOT_Y + 3;
    text(t, &SILK, k[0], 3, y, p.ink, p.bg);
    text_center(t, &SILK, k[1], W / 2, y, p.mid, p.bg);
    text_right(t, &SILK, k[2], W - 3, y, p.ink, p.bg);
}

/// Toast box (x, y, w, h): design left/right 60 px, top 156 px.
const TOAST: (i32, i32, i32, i32) = (20, 52, W - 40, 15);

fn draw_toast(t: &mut T, p: &Palette, m: &str) {
    let (x, y, w, h) = TOAST;
    rbox(t, x - 1, y - 1, w + 2, h + 2, 2, Some(p.bg), p.ink);
    text_center(t, &SILK, m, W / 2, y + 4, p.bg, p.ink);
}

// ---------------------------------------------------------------------------
// Home: two VFO boxes.

fn draw_vfo(t: &mut T, p: &Palette, v: &Vfo, i: i32) {
    let (x, w, h) = (3, W - 6, 49);
    let y = STATUS_H + 2 + i * (h + 2);
    let (bd, fg) = if v.active { (p.ink, p.ink) } else { (p.soft, p.mid) };
    rbox(t, x, y, w, h, 2, Some(bd), p.bg);
    // badge + name + mode
    rbox(t, x + 3, y + 3, 9, 9, 1, None, if v.active { p.ink } else { p.mid });
    text_center(t, &SILK, v.side, x + 8, y + 4, p.bg, if v.active { p.ink } else { p.mid });
    text(t, &SILK, v.name.as_str(), x + 16, y + 4, fg, p.bg);
    text_right(t, &SILK, v.mode.as_str(), x + w - 4, y + 4, fg, p.bg);
    // frequency (or entry)
    let fy = y + 16;
    match &v.entry {
        Some(e) => {
            let mut b: Buf<10> = Buf::new();
            let digits = e.as_str().as_bytes();
            if v.mode.as_str().starts_with("CH") {
                b.s("CH ");
                for k in 0..3 {
                    b.ch(*digits.get(k).unwrap_or(&b'_'));
                }
            } else {
                for k in 0..6 {
                    if k == 3 {
                        b.ch(b'.');
                    }
                    b.ch(*digits.get(k).unwrap_or(&b'_'));
                }
            }
            fill(t, x + 2, fy, w - 4, BIG.h as i32, p.bg);
            text_right(t, &BIG, b.as_str(), x + w - 4 - 15, fy, fg, p.bg);
        }
        None => big_freq(t, v.hz, x + w - 4, fy, fg, p.bg),
    }
    // bottom row: tags, or the S-meter while receiving
    let ty = y + h - 12;
    match v.meter {
        Some(segs) => meter(t, p, x + 4, ty + 1, w - 8, 7, segs, p.ink),
        None => {
            let tb = if v.active { p.ink } else { p.soft };
            let mut tx = x + 4;
            tx = tag(t, ["L", "M", "H"][v.power as usize % 3], tx, ty, tb, fg, p.bg) + 2;
            tx = tag(t, if v.wide { "W" } else { "N" }, tx, ty, tb, fg, p.bg) + 2;
            if !v.step.is_empty() {
                tx = tag(t, v.step, tx, ty, tb, fg, p.bg) + 2;
            }
            if !v.tone.as_str().is_empty() {
                tx = tag(t, v.tone.as_str(), tx, ty, tb, fg, p.bg) + 2;
            }
            if !v.shift.as_str().is_empty() {
                tag(t, v.shift.as_str(), tx, ty, tb, fg, p.bg);
            }
        }
    }
}

/// 15-segment S-meter (S1..S9, +20..+60).
fn meter(t: &mut T, p: &Palette, x: i32, y: i32, w: i32, h: i32, segs: u8, ink: Rgb565) {
    let sw = (w - 14) / 15;
    let x0 = x + (w - (sw * 15 + 14)) / 2;
    for i in 0..15 {
        let sx = x0 + i * (sw + 1);
        let lit = (segs as i32) > i;
        rbox(t, sx, y, sw, h, 0, Some(ink), if lit { ink } else { p.bg });
    }
}

// ---------------------------------------------------------------------------
// Menu: 3x2 tiles per page.

fn draw_tile(t: &mut T, p: &Palette, cur: u8, i: u8) {
    let page = cur / MENU_PAGE;
    let item = page * MENU_PAGE + i;
    let col = (i % 3) as i32;
    let row = (i / 3) as i32;
    let tw = [49, 49, 50][col as usize];
    let x = 3 + col * 52;
    let th = 41;
    let y = BODY_Y + 3 + row * (th + 3);
    if item as usize >= MENU.len() {
        fill(t, x, y, tw, th, p.bg);
        return;
    }
    let sel = item == cur;
    let (bgc, fg) = if sel { (p.ink, p.bg) } else { (p.bg, p.ink) };
    rbox(t, x, y, tw, th, 2, Some(p.ink), bgc);
    let mut n: Buf<4> = Buf::new();
    n.u(i as u32 + 1, 1);
    text(t, &SILK, n.as_str(), x + 3, y + 2, fg, bgc);
    sprite(t, &icons::ICONS[item as usize], 16, x + tw / 2 - 8, y + 6, fg, bgc);
    text_center(t, &SILK, MENU[item as usize], x + tw / 2, y + 25, fg, bgc);
    if !sel {
        // dithered foot (6 px checker in the design)
        let it = (0..2).flat_map(|r| (0..tw - 4).map(move |c| if (r + c) % 2 == 0 { p.ink } else { p.bg }));
        t.fill_contiguous(&Rectangle::new(Point::new(x + 2, y + th - 3), Size::new((tw - 4) as u32, 2)), it).ok();
    }
}

// ---------------------------------------------------------------------------
// Lists (settings, weather, info): 7 rows of 12 px.

const ROWS: u16 = 7;
const ROW_H: i32 = 12;

/// First visible row for a list of `len` rows with cursor `cur`.
pub fn list_top(len: u16, cur: u16) -> u16 {
    if cur == NO_CUR || len <= ROWS {
        return 0;
    }
    cur.saturating_sub(3).min(len - ROWS)
}

fn draw_list_part<S: Src>(t: &mut T, p: &Palette, s: &S, i: usize) {
    let li = s.list();
    let sb = li.len > ROWS;
    let right = if sb { W - 9 } else { W - 3 };
    if i == 7 {
        // scrollbar (or nothing)
        if sb {
            let (y0, h) = (BODY_Y + 2, ROWS as i32 * ROW_H);
            fill(t, W - 6, y0, 3, h, p.bg);
            fill(t, W - 5, y0, 1, h, p.soft);
            let top = list_top(li.len, li.cur) as i32;
            let th = (h * ROWS as i32 / li.len as i32).max(4);
            let ty = y0 + h * top / li.len as i32;
            fill(t, W - 6, ty, 3, th, p.ink);
        }
        return;
    }
    let idx = list_top(li.len, li.cur) + i as u16;
    let y = BODY_Y + 2 + i as i32 * ROW_H;
    if idx >= li.len {
        fill(t, 3, y, right - 3, ROW_H, p.bg);
        return;
    }
    let r = s.row(idx);
    let sel = idx == li.cur;
    let (bgc, fg, nc) = if sel { (p.ink, p.bg, p.bg) } else { (p.bg, p.ink, p.mid) };
    rbox(t, 3, y, right - 3, ROW_H, 1, None, bgc);
    let ty = y + 1;
    if li.num_w > 0 {
        text(t, &VT, r.num.as_str(), 6, ty, nc, bgc);
    }
    text(t, &VT, r.label.as_str(), 6 + li.num_w as i32, ty, fg, bgc);
    text_right(t, &VT, r.val.as_str(), right - 3, ty, fg, bgc);
}

// ---------------------------------------------------------------------------
// Edit: name, < value >, description, option dots.

const ARROW_L: [u16; 9] = [0x0800, 0x1800, 0x3800, 0x7800, 0xF800, 0x7800, 0x3800, 0x1800, 0x0800];
const ARROW_R: [u16; 9] = [0x8000, 0xC000, 0xE000, 0xF000, 0xF800, 0xF000, 0xE000, 0xC000, 0x8000];

fn draw_edit(t: &mut T, p: &Palette, e: &EditInfo) {
    fill(t, 0, BODY_Y, W, FOOT_Y - BODY_Y, p.bg);
    let cx = W / 2;
    let mut name: Buf<20> = Buf::new();
    for b in e.name.bytes() {
        name.ch(b.to_ascii_uppercase());
    }
    text_center(t, &SILK, name.as_str(), cx, BODY_Y + 6, p.mid, p.bg);
    let vy = BODY_Y + 17;
    text_center(t, &BIG, e.val.as_str(), cx, vy, p.ink, p.bg);
    sprite(t, &ARROW_L, 5, 10, vy + 3, p.ink, p.bg);
    sprite(t, &ARROW_R, 5, W - 15, vy + 3, p.ink, p.bg);
    // description: VT, wrapped to two lines of 21 chars
    let desc = e.desc.as_bytes();
    let max = 21usize;
    let mut start = 0usize;
    for line in 0..2 {
        if start >= desc.len() {
            break;
        }
        let mut end = (start + max).min(desc.len());
        if end < desc.len() {
            if let Some(sp) = desc[start..end].iter().rposition(|&c| c == b' ') {
                end = start + sp;
            }
        }
        let s = core::str::from_utf8(&desc[start..end]).unwrap_or("");
        text_center(t, &VT, s, cx, BODY_Y + 39 + line * 11, p.mid, p.bg);
        start = end + 1;
    }
    // option dots (4 px squares)
    let n = e.n.min(20) as i32;
    let dw = n * 6 - 2;
    for k in 0..n {
        let dx = cx - dw / 2 + k * 6;
        rbox(t, dx, BODY_Y + 66, 4, 4, 0, Some(p.ink), if k == e.cur as i32 { p.ink } else { p.bg });
    }
}

// ---------------------------------------------------------------------------
// RX full screen and TX.

fn s_label(segs: u8, b: &mut Buf<8>) {
    if segs <= 9 {
        b.ch(b'S').u(segs as u32, 1);
    } else {
        b.s("S9+").u((segs as u32 - 9) * 10, 2);
    }
}

fn draw_rx(t: &mut T, p: &Palette, r: &RxInfo, i: usize) {
    match i {
        0 => {
            fill(t, 0, BODY_Y, W, 26, p.bg);
            big_freq_center(t, r.hz, W / 2, BODY_Y + 4, p.ink, p.bg);
            text_center(t, &SILK, r.name, W / 2, BODY_Y + 21, p.mid, p.bg);
        }
        1 => {
            let y = BODY_Y + 32;
            fill(t, 0, y, W, 22, p.bg);
            meter(t, p, 4, y, W - 8, 8, r.segs, p.ink);
            const LB: [(i32, &str); 8] =
                [(0, "1"), (2, "3"), (4, "5"), (6, "7"), (8, "9"), (10, "+20"), (12, "+40"), (14, "+60")];
            let sw = (W - 8 - 14) / 15;
            let x0 = 4 + (W - 8 - (sw * 15 + 14)) / 2;
            for (k, l) in LB {
                text_center(t, &SILK, l, x0 + k * (sw + 1) + sw / 2, y + 11, p.ink, p.bg);
            }
        }
        _ => {
            let y = FOOT_Y - 15;
            fill(t, 0, y, W, 14, p.bg);
            let mut b: Buf<16> = Buf::new();
            b.s("RSSI ").i(r.dbm).s(" dBm");
            text(t, &VT, b.as_str(), 5, y + 2, p.ink, p.bg);
            let mut s: Buf<8> = Buf::new();
            s_label(r.segs, &mut s);
            let w = SILK.width(s.as_str()) + 6;
            rbox(t, W - 4 - w, y + 2, w, 10, 1, None, p.ink);
            text(t, &SILK, s.as_str(), W - 4 - w + 3, y + 4, p.bg, p.ink);
        }
    }
}

const TX_ICON: [u16; 8] = [0x8010, 0xA050, 0xA650, 0xA650, 0xA650, 0x8610, 0x8610, 0x0600];

fn mmss(s: u32, b: &mut Buf<16>) {
    b.u(s / 60, 2).ch(b':').u(s % 60, 2);
}

fn draw_tx(t: &mut T, p: &Palette, x: &TxInfo, i: usize) {
    // inverted panel, inset like the design (6/9 px -> 2/3 px)
    let (px, py, pw, ph) = (3, STATUS_H + 2, W - 6, FOOT_Y - STATUS_H - 4);
    let (ink, bg) = (p.bg, p.ink); // swapped on the panel
    match i {
        0 => {
            rbox(t, px, py, pw, ph, 2, None, bg);
            sprite(t, &TX_ICON, 12, px + 5, py + 4, ink, bg);
            let mut h: Buf<8> = Buf::new();
            h.s("TX  ").s(x.side);
            text(t, &SILK, h.as_str(), px + 20, py + 5, ink, bg);
            let pl = ["LOW 1W", "MID 5W", "HIGH 10W"][x.power as usize % 3];
            text_right(t, &SILK, pl, px + pw - 5, py + 5, ink, bg);
        }
        1 => {
            fill(t, px + 2, py + 17, pw - 4, 26, bg);
            big_freq_center(t, x.hz, W / 2, py + 18, ink, bg);
            text_center(t, &SILK, x.name, W / 2, py + 35, ink, bg);
        }
        2 => {
            let y = py + 50;
            fill(t, px + 2, y, pw - 4, 8, bg);
            text(t, &SILK, "PWR", px + 5, y + 1, ink, bg);
            let on = [2, 5, 10][x.power as usize % 3];
            for k in 0..10 {
                fill(t, px + 25 + k * 12, y, 10, 6, if k < on { ink } else { p.dim });
            }
        }
        _ => {
            let y = py + 64;
            fill(t, px + 2, y, pw - 4, 24, bg);
            text(t, &SILK, "TOT", px + 5, y + 1, ink, bg);
            let bw = pw - 30;
            rbox(t, px + 25, y, bw, 6, 0, Some(ink), bg);
            if x.tot_s > 0 {
                let fw = ((bw as u32) * x.elapsed_s.min(x.tot_s) / x.tot_s) as i32;
                fill(t, px + 25, y, fw, 6, ink);
            }
            let mut b: Buf<16> = Buf::new();
            mmss(x.elapsed_s, &mut b);
            b.s(" / ");
            mmss(x.tot_s, &mut b);
            text_center(t, &VT, b.as_str(), W / 2, y + 11, ink, bg);
        }
    }
}

// ---------------------------------------------------------------------------
// Scan, FM, DTMF, stopwatch, spectrum.

fn mhz3(hz: u32, b: &mut Buf<16>) {
    b.u(hz / 1_000_000, 1).ch(b'.').u((hz / 1000) % 1000, 3);
}

fn draw_scan(t: &mut T, p: &Palette, sc: &ScanInfo, i: usize) {
    match i {
        0 => {
            fill(t, 0, BODY_Y, W, 28, p.bg);
            big_freq_center(t, sc.hz, W / 2, BODY_Y + 3, p.ink, p.bg);
            text_center(t, &SILK, sc.status, W / 2, BODY_Y + 20, p.ink, p.bg);
        }
        1 => {
            // range bar with position marker (design: 21 px bar, ticks every 24 px)
            let y = BODY_Y + 31;
            fill(t, 0, y - 1, W, 18, p.bg);
            let (x0, w) = (5, W - 10);
            rbox(t, x0, y, w, 7, 0, Some(p.ink), p.bg);
            let mut k = x0 + 8;
            while k < x0 + w - 1 {
                fill(t, k, y + 1, 1, 5, p.soft);
                k += 8;
            }
            if sc.ch.is_none() && sc.hi_hz > sc.lo_hz {
                let span = (sc.hi_hz - sc.lo_hz) as u64;
                let pos = ((sc.hz.saturating_sub(sc.lo_hz)) as u64 * (w as u64 - 3) / span) as i32;
                fill(t, x0 + pos, y - 1, 3, 9, p.ink);
            }
            let mut lo: Buf<16> = Buf::new();
            let mut hi: Buf<16> = Buf::new();
            if let Some(c) = sc.ch {
                lo.s("CH ").u(c as u32, 3);
            } else {
                mhz3(sc.lo_hz, &mut lo);
                mhz3(sc.hi_hz, &mut hi);
            }
            text(t, &SILK, lo.as_str(), x0, y + 9, p.mid, p.bg);
            text_right(t, &SILK, hi.as_str(), x0 + w, y + 9, p.mid, p.bg);
        }
        _ => {
            let y = BODY_Y + 51;
            fill(t, 0, y, W, FOOT_Y - y, p.bg);
            text(t, &SILK, if sc.nhits > 0 { "LAST HITS" } else { "NO HITS YET" }, 5, y, p.mid, p.bg);
            for k in 0..sc.nhits.min(3) as i32 {
                let mut b: Buf<16> = Buf::new();
                let f = sc.hits[k as usize];
                b.u(f / 1_000_000, 1).ch(b'.').u((f / 100) % 10_000, 4);
                text(t, &VT, b.as_str(), 5, y + 8 + k * 10, p.ink, p.bg);
            }
        }
    }
}

fn draw_fm(t: &mut T, p: &Palette, f: &FmInfo, i: usize) {
    match i {
        0 => {
            fill(t, 0, BODY_Y, W, 22, p.bg);
            let mut b: Buf<8> = Buf::new();
            b.u(f.f as u32 / 10, 1).ch(b'.').u(f.f as u32 % 10, 1);
            let w = BIG.width(b.as_str()) + 3 + SILK.width("MHZ");
            let x = W / 2 - w / 2;
            let e = text(t, &BIG, b.as_str(), x, BODY_Y + 4, p.ink, p.bg);
            text(t, &SILK, "MHZ", e + 3, BODY_Y + 11, p.ink, p.bg);
        }
        1 => {
            // tuning scale 76..108 MHz, 33 ticks
            let y = BODY_Y + 28;
            fill(t, 0, y - 1, W, 20, p.bg);
            let (x0, w) = (5, W - 10);
            for k in 0..33 {
                let x = x0 + k * (w - 1) / 32;
                let h = if k % 4 == 0 { 8 } else { 4 };
                fill(t, x, y + 10 - h, 1, h, p.ink);
            }
            let pos = (f.f as i32 - 760).clamp(0, 320) * (w - 1) / 320;
            fill(t, x0 + pos - 1, y - 1, 2, 12, p.ink);
            for (k, l) in ["76", "84", "92", "100", "108"].iter().enumerate() {
                let x = x0 + k as i32 * (w - 1) / 4;
                if k == 0 {
                    text(t, &SILK, l, x, y + 12, p.mid, p.bg);
                } else if k == 4 {
                    text_right(t, &SILK, l, x + 1, y + 12, p.mid, p.bg);
                } else {
                    text_center(t, &SILK, l, x, y + 12, p.mid, p.bg);
                }
            }
        }
        _ => {
            let y = BODY_Y + 52;
            fill(t, 0, y, W, FOOT_Y - y - 1, p.bg);
            let bw = (W - 6 - 9) / 4;
            for k in 0..4 {
                let x = 3 + k as i32 * (bw + 3);
                let sel = f.presets[k] == f.f && f.preset as usize == k;
                let (bg, fg) = if sel { (p.ink, p.bg) } else { (p.bg, p.ink) };
                rbox(t, x, y, bw, 22, 1, Some(p.ink), bg);
                let mut l: Buf<4> = Buf::new();
                l.ch(b'P').u(k as u32 + 1, 1);
                text_center(t, &SILK, l.as_str(), x + bw / 2, y + 3, fg, bg);
                let mut b: Buf<8> = Buf::new();
                b.u(f.presets[k] as u32 / 10, 1).ch(b'.').u(f.presets[k] as u32 % 10, 1);
                text_center(t, &VT, b.as_str(), x + bw / 2, y + 10, fg, bg);
            }
        }
    }
}

fn draw_dtmf(t: &mut T, p: &Palette, d: &Buf<16>) {
    fill(t, 0, BODY_Y, W, FOOT_Y - BODY_Y, p.bg);
    let y = BODY_Y + 10;
    rbox(t, 3, y, W - 6, 32, 2, Some(p.ink), p.bg);
    let s = d.as_str();
    // last 12 characters fit in the box
    let shown = &s[s.len().saturating_sub(12)..];
    let mut b: Buf<16> = Buf::new();
    b.s(shown).ch(b'_');
    text_right(t, &BIG, b.as_str(), W - 8, y + 9, p.ink, p.bg);
    text_center(t, &VT, "Keys 0-9, * and # dial", W / 2, y + 40, p.mid, p.bg);
    text_center(t, &SILK, "MENU SENDS ON THE ACTIVE SIDE", W / 2, y + 56, p.mid, p.bg);
}

fn tsec(ms: u32, b: &mut Buf<16>) {
    let s = ms / 1000;
    b.u(s / 60, 2).ch(b':').u(s % 60, 2).ch(b'.').u((ms / 100) % 10, 1);
}

fn draw_timer(t: &mut T, p: &Palette, tm: &TimerInfo, i: usize) {
    if i == 0 {
        fill(t, 0, BODY_Y, W, 34, p.bg);
        let mut b: Buf<16> = Buf::new();
        tsec(tm.ms, &mut b);
        text_center(t, &BIG, b.as_str(), W / 2, BODY_Y + 12, p.ink, p.bg);
        return;
    }
    let y = BODY_Y + 38;
    fill(t, 0, y, W, FOOT_Y - y - 1, p.bg);
    fill(t, 6, y, W - 12, 1, p.ink);
    for k in 0..tm.nlaps.min(2) as i32 {
        let mut n: Buf<8> = Buf::new();
        n.s("LAP ").u((tm.nlaps as i32 - k) as u32, 1);
        let mut b: Buf<16> = Buf::new();
        tsec(tm.laps[k as usize], &mut b);
        text(t, &VT, n.as_str(), 8, y + 5 + k * 12, p.mid, p.bg);
        text_right(t, &VT, b.as_str(), W - 8, y + 5 + k * 12, p.ink, p.bg);
    }
    if tm.nlaps == 0 {
        text_center(t, &VT, if tm.running { "* takes a lap" } else { "MENU starts" }, W / 2, y + 5, p.mid, p.bg);
    }
}

fn draw_spec(t: &mut T, p: &Palette, sp: &SpecInfo, i: usize) {
    let (x0, y0, h) = (4, BODY_Y + 3, 62);
    if i == 0 {
        // 40 bars, 3 px wide + 1 gap = 160 - 8
        for k in 0..40 {
            let lv = (sp.levels[k] as i32 * h / 80).min(h);
            let x = x0 + k as i32 * 4 - 0;
            fill(t, x, y0, 3, h - lv, p.bg);
            fill(t, x, y0 + h - lv, 3, lv, if k == 20 { p.mid } else { p.ink });
        }
        fill(t, x0 + 20 * 4 + 1, y0, 1, h - (sp.levels[20] as i32 * h / 80).min(h), p.soft);
        fill(t, x0, y0 + h, W - 8, 1, p.ink);
        return;
    }
    let y = y0 + h + 3;
    fill(t, 0, y, W, FOOT_Y - y - 1, p.bg);
    let half = sp.step_hz * 20;
    let mut lo: Buf<16> = Buf::new();
    let mut c: Buf<16> = Buf::new();
    let mut hi: Buf<16> = Buf::new();
    mhz3(sp.center_hz.saturating_sub(half), &mut lo);
    mhz3(sp.center_hz, &mut c);
    mhz3(sp.center_hz + half, &mut hi);
    text(t, &SILK, lo.as_str(), x0, y, p.mid, p.bg);
    text_center(t, &SILK, c.as_str(), W / 2, y, p.ink, p.bg);
    text_right(t, &SILK, hi.as_str(), W - 4, y, p.mid, p.bg);
    // peak readout
    let (mut bi, mut bv) = (20usize, 0u8);
    for (k, &v) in sp.levels.iter().enumerate() {
        if v > bv {
            bv = v;
            bi = k;
        }
    }
    let mut pk: Buf<24> = Buf::new();
    pk.s("PEAK ");
    let f = (sp.center_hz + bi as u32 * sp.step_hz).wrapping_sub(half);
    pk.u(f / 1_000_000, 1).ch(b'.').u((f / 1000) % 1000, 3).s("  ").i(bv as i32 - 130).s(" dBm");
    text_center(t, &VT, pk.as_str(), W / 2, y + 9, p.ink, p.bg);
}

// ---------------------------------------------------------------------------
// Boot and PC link (drawn once, outside the region system).

pub fn clear<D: DrawTarget<Color = Rgb565> + ?Sized>(d: &mut D, theme: u8) {
    fill(d, 0, 0, W, H, palette(theme).bg);
}

pub fn draw_boot<D: DrawTarget<Color = Rgb565> + ?Sized>(d: &mut D, theme: u8, chip_id: u16, cal_ok: bool) {
    let p = palette(theme);
    clear(d, theme);
    let mut w = Wrap(d);
    let t: &mut T = &mut w;
    text_center(t, &SILK, "M A R E X", W / 2, 22, p.ink, p.bg);
    text_center(t, &BIG, "UV-5RH", W / 2, 34, p.ink, p.bg);
    let mut v: Buf<24> = Buf::new();
    v.s("FW ").s(env!("CARGO_PKG_VERSION")).s("  ").s(env!("MAREX_GIT_REV"));
    text_center(t, &SILK, v.as_str(), W / 2, 56, p.mid, p.bg);
    // progress bar (full: boot is done when this shows)
    rbox(t, 32, 70, 96, 7, 0, Some(p.ink), p.bg);
    fill(t, 34, 72, 92, 3, p.ink);
    let mut c: Buf<24> = Buf::new();
    c.s("RF ").hex16(chip_id).s(if chip_id == 0x4829 { " OK" } else { " ??" });
    c.s(if cal_ok { "  CAL OK" } else { "  NO CAL" });
    text_center(t, &SILK, c.as_str(), W / 2, 84, p.mid, p.bg);
}

pub fn draw_pc_link<D: DrawTarget<Color = Rgb565> + ?Sized>(d: &mut D, theme: u8) {
    let p = palette(theme);
    clear(d, theme);
    let mut w = Wrap(d);
    let t: &mut T = &mut w;
    text_center(t, &BIG, "PC LINK", W / 2, 44, p.ink, p.bg);
    text_center(t, &SILK, "READING MEMORY", W / 2, 66, p.mid, p.bg);
}
