//! Marex application state machine: VFO A/B with channel (MR) mode, channel
//! memory in the stock layout, menu pages (settings, weather, channels,
//! scan, FM radio, DTMF, stopwatch, spectrum, NOR viewer), TX guarded by
//! band + calibration.

use cortex_m::peripheral::SYST;

use crate::cal::Calibration;
use crate::channels::{self, Channel, Index};
use crate::device::flashlight::Flashlight;
use crate::device::fm_radio::FmRadio;
use crate::device::keypad::{KeyEvent, KeyEventKind, KeyId, Keypad};
use crate::device::radio::{BandLock, FreqRange, Power, Radio};
use crate::drivers::fd6818b::Modulation;
use crate::drivers::fd6818b::SubAudio;
use crate::fmt::Buf;
use crate::hal::uptime;
use crate::settings::{RxDisplay, Settings, StatusInfo, OFFSETS_KHZ, STEPS_HZ};
use crate::ui;

mod dev;
mod view;

/// EU (IARU R1) amateur allocations this radio can reach. TX is refused
/// anywhere else.
/// RX windows (FD6818B synthesizer 16-560 / 740-1120 MHz). Sensitivity
/// outside the VHF/UHF filters is lower but usable. Scan wraps per window.
const RX_BANDS: [FreqRange; 8] = [
    FreqRange { low_hz: 18_000_000, high_hz: 107_999_999 },
    FreqRange { low_hz: 108_000_000, high_hz: 136_999_999 },
    FreqRange { low_hz: 137_000_000, high_hz: 174_000_000 },
    FreqRange { low_hz: 174_000_001, high_hz: 349_999_999 },
    FreqRange { low_hz: 350_000_000, high_hz: 399_999_999 },
    FreqRange { low_hz: 400_000_000, high_hz: 520_000_000 },
    FreqRange { low_hz: 520_000_001, high_hz: 560_000_000 },
    FreqRange { low_hz: 740_000_000, high_hz: 1_000_000_000 },
];

/// Airband: received in AM, never transmitted (enter_tx refuses non-FM).
pub fn is_air(hz: u32) -> bool {
    (108_000_000..137_000_000).contains(&hz)
}

const TOT_MS: u32 = 180_000;
const SAVE_DELAY_MS: u32 = 3_000;
const MSG_MS: u32 = 1_500;
const BATT_REF_CV: u32 = 760;
pub const RSSI_DBM_BASE: i32 = 170;
/// Scan resumes this long after the carrier drops.
const SCAN_RESUME_MS: u32 = 3_000;
pub const SPEC_BINS: usize = 40;

pub const WX_FREQS: [u32; 7] = [
    162_550_000, 162_400_000, 162_475_000, 162_425_000, 162_450_000, 162_500_000, 162_525_000,
];
pub const BACKLIGHT_CHOICES: [u8; 6] = [0, 5, 10, 15, 30, 60];
/// BAND key presets (design: 145.5 / 223.5 / 433.5).
const BAND_PRESETS: [u32; 4] = [118_000_000, 145_500_000, 223_500_000, 433_500_000];
/// NOR viewer bookmarks (MENU cycles): channels, VFO, settings, cal, logo.
const NOR_MARKS: [u32; 5] = [0x0000, 0x8000, 0x9000, 0xF000, 0xC_0000];
const NOR_ROW: u32 = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ListKind {
    Radio,
    Display,
    Weather,
    Info,
    Channels,
    Nor,
    Dev,
    Uart,
    Regs,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Home,
    Entry,
    Menu,
    List(ListKind),
    Edit(ListKind),
    Scan,
    Fm,
    Dtmf,
    Timer,
    Spectrum,
}

/// Menu indices (ui::MENU order).
mod item {
    pub const CHANNEL: u8 = 0;
    pub const SCAN: u8 = 1;
    pub const RADIO: u8 = 2;
    pub const DISPLAY: u8 = 3;
    pub const FM: u8 = 4;
    pub const WEATHER: u8 = 5;
    pub const COPY: u8 = 6;
    pub const DTMF: u8 = 7;
    pub const TIMER: u8 = 8;
    pub const INFO: u8 = 9;
    pub const DEV: u8 = 10;
    pub const TORCH: u8 = 11;
    pub const SPECTRUM: u8 = 12;
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Squelch,
    Step,
    Power,
    Bandwidth,
    RxTone,
    TxTone,
    Shift,
    Offset,
    TxLock,
    Beep,
    Theme,
    RxView,
    StatusInfo,
    Backlight,
}

const RADIO_SET: [Setting; 10] = [
    Setting::Squelch,
    Setting::Step,
    Setting::Power,
    Setting::Bandwidth,
    Setting::RxTone,
    Setting::TxTone,
    Setting::Shift,
    Setting::Offset,
    Setting::TxLock,
    Setting::Beep,
];
const DISPLAY_SET: [Setting; 4] =
    [Setting::Theme, Setting::RxView, Setting::StatusInfo, Setting::Backlight];
const INFO_ROWS: u16 = 8;
const STEP_LABELS: [&str; 6] = ["5K", "6.25K", "10K", "12.5K", "25K", "100K"];

impl Setting {
    pub fn code(self) -> &'static str {
        match self {
            Setting::Squelch => "SQL",
            Setting::Step => "STEP",
            Setting::Power => "TXP",
            Setting::Bandwidth => "W/N",
            Setting::RxTone => "R-TONE",
            Setting::TxTone => "T-TONE",
            Setting::Shift => "SFT-D",
            Setting::Offset => "OFFSET",
            Setting::TxLock => "TX BAND",
            Setting::Beep => "BEEP",
            Setting::Theme => "THEME",
            Setting::RxView => "RX-VW",
            Setting::StatusInfo => "STATUS",
            Setting::Backlight => "ABR",
        }
    }

    /// Short label for list rows.
    pub fn short(self) -> &'static str {
        match self {
            Setting::Squelch => "Squelch",
            Setting::Step => "Step",
            Setting::Power => "TX power",
            Setting::Bandwidth => "Bandwidth",
            Setting::RxTone => "RX tone",
            Setting::TxTone => "TX tone",
            Setting::Shift => "Shift",
            Setting::Offset => "Offset",
            Setting::TxLock => "TX band",
            Setting::Beep => "Key beep",
            Setting::Theme => "Backlight",
            Setting::RxView => "RX view",
            Setting::StatusInfo => "Status bar",
            Setting::Backlight => "Light time",
        }
    }

    /// Full name, shown above the value when editing.
    pub fn name(self) -> &'static str {
        match self {
            Setting::Squelch => "Squelch level",
            Setting::Step => "Tuning step",
            Setting::Power => "TX power",
            Setting::Bandwidth => "Bandwidth",
            Setting::RxTone => "RX CTCSS / DCS",
            Setting::TxTone => "TX CTCSS / DCS",
            Setting::Shift => "Shift direction",
            Setting::Offset => "Offset",
            Setting::TxLock => "TX band",
            Setting::Beep => "Key beep",
            Setting::Theme => "Backlight colour",
            Setting::RxView => "RX view",
            Setting::StatusInfo => "Status info",
            Setting::Backlight => "Backlight time",
        }
    }

    pub fn desc(self) -> &'static str {
        match self {
            Setting::Squelch => "Mutes noise until a signal opens it",
            Setting::Step => "How far one up/down moves in VFO",
            Setting::Power => "HIGH 10 W, MID 5 W, LOW 1 W",
            Setting::Bandwidth => "25 kHz wide or 12.5 kHz narrow",
            Setting::RxTone => "Sub-tone needed to open squelch (VFO)",
            Setting::TxTone => "Sub-tone sent on transmit (VFO)",
            Setting::Shift => "Repeater offset direction (VFO)",
            Setting::Offset => "Repeater shift in MHz",
            Setting::TxLock => "Where TX is allowed. Air is RX only",
            Setting::Beep => "Tone on every key press",
            Setting::Theme => "Screen tint, like an LCD backlight",
            Setting::RxView => "S-meter bar on Home, or a full screen",
            Setting::StatusInfo => "Battery voltage or uptime, top right",
            Setting::Backlight => "Seconds before the screen dims",
        }
    }

    pub fn choices(self) -> u8 {
        match self {
            Setting::Squelch => 10,
            Setting::Step => STEPS_HZ.len() as u8,
            Setting::Power => 3,
            Setting::RxTone | Setting::TxTone => channels::TONE_CHOICES,
            Setting::Shift => 3,
            Setting::Offset => OFFSETS_KHZ.len() as u8,
            Setting::TxLock => 10,
            Setting::Theme => ui::theme::THEMES.len() as u8,
            Setting::Backlight => BACKLIGHT_CHOICES.len() as u8,
            _ => 2,
        }
    }

    pub fn label(self, v: u8, b: &mut Buf<12>) {
        let v = v as usize;
        match self {
            Setting::Squelch => {
                b.u(v as u32, 1);
            }
            Setting::Step => {
                b.s(STEP_LABELS[v % 6]);
            }
            Setting::Power => {
                b.s(["LOW", "MID", "HIGH"][v % 3]);
            }
            Setting::Bandwidth => {
                b.s(["NARROW", "WIDE"][v % 2]);
            }
            Setting::RxTone | Setting::TxTone => channels::tone_label(channels::tone_code(v as u8), b),
            Setting::Shift => {
                b.s(["OFF", "+", "-"][v % 3]);
            }
            Setting::Offset => {
                let k = OFFSETS_KHZ[v % OFFSETS_KHZ.len()];
                b.u(k / 1000, 1).ch(b'.').u(k % 1000, 3);
            }
            Setting::TxLock => {
                b.s(BandLock::from_u8(v as u8).label());
            }
            Setting::Beep => {
                b.s(["OFF", "ON"][v % 2]);
            }
            Setting::Theme => {
                b.s(ui::theme::THEME_NAMES[v % ui::theme::THEME_NAMES.len()]);
            }
            Setting::RxView => {
                b.s(["BAR", "FULL"][v % 2]);
            }
            Setting::StatusInfo => {
                b.s(["VOLT", "UPTIME"][v % 2]);
            }
            Setting::Backlight => {
                b.s(["ALWAYS", "5S", "10S", "15S", "30S", "60S"][v % 6]);
            }
        }
    }
}

fn settings_of(k: ListKind) -> &'static [Setting] {
    match k {
        ListKind::Radio => &RADIO_SET,
        ListKind::Display => &DISPLAY_SET,
        _ => &[],
    }
}

pub fn band_name(hz: u32) -> &'static str {
    match hz {
        108_000_000..=136_999_999 => "AIR",
        144_000_000..=146_000_000 => "2M",
        162_400_000..=162_550_000 => "WEATHER",
        156_000_000..=162_399_999 => "MARINE",
        136_000_000..=174_000_000 => "VHF",
        220_000_000..=260_000_000 => "1.25M",
        0..=107_999_999 => "LOW",
        174_000_001..=399_999_999 => "VHF HI",
        740_000_000..=1_120_000_000 => "900",
        430_000_000..=440_000_000 => "70CM",
        446_000_000..=446_200_000 => "PMR",
        _ => "UHF",
    }
}

/// S-meter segments 0..=15 (S1..S9 = 1..9, then +10 dB each).
pub fn s_segments(dbm: i32) -> u8 {
    let s = if dbm >= -93 {
        9 + ((dbm + 93) / 10).min(6)
    } else {
        (9 - (-93 - dbm + 5) / 6).max(0)
    };
    s.clamp(0, 15) as u8
}

fn power_idx(p: Power) -> u8 {
    match p {
        Power::Low => 0,
        Power::Mid => 1,
        Power::High => 2,
    }
}

fn power_of(i: u8) -> Power {
    match i {
        1 => Power::Mid,
        2 => Power::High,
        _ => Power::Low,
    }
}

/// Stock channel power byte (0 H, 1 M, 2 L) <-> our index (0 L, 1 M, 2 H).
fn ch_power(raw: u8) -> u8 {
    2 - raw.min(2)
}

pub fn rx_allowed(hz: u32) -> bool {
    RX_BANDS.iter().any(|r| r.contains(hz))
}

fn band_of(hz: u32) -> Option<FreqRange> {
    RX_BANDS.iter().copied().find(|r| r.contains(hz))
}

fn subaudio(code: u16) -> SubAudio {
    if code > 250 {
        SubAudio::Ctcss(code)
    } else if (1..=210).contains(&code) {
        let (i, inverted) = if code > 105 { (code - 106, true) } else { (code - 1, false) };
        SubAudio::Dcs { code: channels::DCS[(i as usize).min(104)], inverted }
    } else {
        SubAudio::None
    }
}

pub(crate) fn now_ms() -> u32 {
    uptime::now32() / 10
}

fn dtmf_code(k: KeyId) -> Option<u8> {
    Some(match k {
        KeyId::Digit0 => 0,
        KeyId::Digit1 => 1,
        KeyId::Digit2 => 2,
        KeyId::Digit3 => 3,
        KeyId::Digit4 => 4,
        KeyId::Digit5 => 5,
        KeyId::Digit6 => 6,
        KeyId::Digit7 => 7,
        KeyId::Digit8 => 8,
        KeyId::Digit9 => 9,
        KeyId::Asterisk => 14,
        KeyId::Pound => 15,
        _ => return None,
    })
}

/// One visible row of the channel list.
#[derive(Clone, Copy)]
pub struct ChRow {
    pub slot: u16,
    pub rx_hz: u32,
    pub name: [u8; 12],
}

pub struct App<'a> {
    radio: Radio<'a>,
    keypad: Keypad<'a>,
    flashlight: Flashlight<'a>,
    fm_radio: FmRadio<'a>,
    cal: Calibration<'a>,
    pub settings: Settings,
    pub chip_id: u16,
    pub cal_ok: bool,

    pub index: Index,
    /// Channel loaded on each side (MR mode).
    pub ch: [Option<Channel>; 2],

    pub screen: Screen,
    pub menu_idx: u8,
    pub list_idx: u16,
    pub edit_val: u8,
    pub torch: bool,
    pub entry: [u8; 6],
    pub entry_len: u8,

    pub ch_rows: [Option<ChRow>; 7],
    del_armed: Option<u16>,
    pub nor_addr: u32,
    pub nor_rows: [[u8; NOR_ROW as usize]; 7],
    nor_mark: u8,
    dev: dev::Dev,
    am: bool,

    // scan
    pub scan_up: bool,
    pub scan_paused: bool,
    scan_hold_until: u32,
    scan_settle: u8,
    pub hits: [u32; 3],
    pub nhits: u8,

    // fm
    pub fm_preset: u8,

    // dtmf
    pub dtmf: Buf<16>,

    // stopwatch
    pub sw_running: bool,
    sw_start: u32,
    sw_base: u32,
    pub laps: [u32; 2],
    pub nlaps: u8,

    // spectrum
    pub spec: [u8; SPEC_BINS],
    pub spec_center: u32,
    pub spec_step_idx: u8,
    spec_i: u8,
    spec_phase: bool,

    pub transmitting: bool,
    tx_start_ms: u32,
    tot_latched: bool,
    pub audio_open: bool,
    pub rssi_raw: u8,
    pub monitor: bool,
    pub locked: bool,

    last_activity_ms: u32,
    save_due_ms: Option<u32>,
    pub msg: Option<&'static str>,
    msg_until_ms: u32,

    batt: [u16; 4],
    batt_idx: usize,
    rssi_div: u8,
}

impl<'a> App<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        radio: Radio<'a>,
        keypad: Keypad<'a>,
        flashlight: Flashlight<'a>,
        fm_radio: FmRadio<'a>,
        cal: Calibration<'a>,
        settings: Settings,
        chip_id: u16,
        cal_ok: bool,
    ) -> Self {
        let mut s = settings;
        for i in 0..2 {
            if !rx_allowed(s.vfo[i]) {
                s.vfo[i] = Settings::DEFAULT.vfo[i];
            }
        }
        App {
            radio,
            keypad,
            flashlight,
            fm_radio,
            cal,
            settings: s,
            chip_id,
            cal_ok,
            index: Index::new(),
            ch: [None, None],
            screen: Screen::Home,
            menu_idx: 0,
            list_idx: 0,
            edit_val: 0,
            torch: false,
            entry: [0; 6],
            entry_len: 0,
            ch_rows: [None; 7],
            del_armed: None,
            nor_addr: 0,
            nor_rows: [[0xFF; NOR_ROW as usize]; 7],
            nor_mark: 0,
            dev: dev::Dev::new(),
            am: false,
            scan_up: true,
            scan_paused: false,
            scan_hold_until: 0,
            scan_settle: 0,
            hits: [0; 3],
            nhits: 0,
            fm_preset: 0,
            dtmf: Buf::new(),
            sw_running: false,
            sw_start: 0,
            sw_base: 0,
            laps: [0; 2],
            nlaps: 0,
            spec: [0; SPEC_BINS],
            spec_center: 0,
            spec_step_idx: 3,
            spec_i: 0,
            spec_phase: false,
            transmitting: false,
            tx_start_ms: 0,
            tot_latched: false,
            audio_open: false,
            rssi_raw: 0,
            monitor: false,
            locked: false,
            last_activity_ms: 0,
            save_due_ms: None,
            msg: None,
            msg_until_ms: 0,
            batt: [0; 4],
            batt_idx: 0,
            rssi_div: 0,
        }
    }

    pub fn cal_mut(&mut self) -> &mut Calibration<'a> {
        &mut self.cal
    }

    pub fn start(&mut self, syst: &mut SYST) {
        self.radio.set_tx_allowed(BandLock::from_u8(self.settings.tx_lock).tx_ranges());
        self.radio.set_beeps_enabled(self.settings.beep);
        self.radio.set_sql_level(syst, self.settings.squelch);
        self.index.scan(&mut self.cal.nor);
        for side in 0..2 {
            if self.settings.mr[side] {
                let slot = self.settings.slot[side];
                self.ch[side] = if self.index.has(slot) { channels::read(&mut self.cal.nor, slot) } else { None };
                if self.ch[side].is_none() {
                    self.settings.mr[side] = false;
                }
            }
        }
        self.apply_active(syst);
        for _ in 0..4 {
            self.sample_battery();
        }
        self.last_activity_ms = now_ms();
    }

    fn side(&self) -> usize {
        (self.settings.active & 1) as usize
    }

    /// The channel shown on the active side, when it is in MR mode.
    fn active_ch(&self) -> Option<&Channel> {
        let s = self.side();
        if self.settings.mr[s] {
            self.ch[s].as_ref()
        } else {
            None
        }
    }

    pub fn rx_hz(&self) -> u32 {
        self.active_ch().map_or(self.settings.freq(), |c| c.rx_hz)
    }

    pub fn tx_hz(&self) -> u32 {
        match self.active_ch() {
            Some(c) => c.tx_hz,
            None => {
                let f = self.settings.freq();
                let off = OFFSETS_KHZ[self.settings.offset_idx as usize % OFFSETS_KHZ.len()] * 1000;
                match self.settings.shift {
                    1 => f + off,
                    2 => f.saturating_sub(off),
                    _ => f,
                }
            }
        }
    }

    pub fn tx_power_idx(&self) -> u8 {
        self.active_ch().map_or(power_idx(self.settings.power), |c| ch_power(c.power))
    }

    pub fn wide(&self) -> bool {
        self.active_ch().map_or(self.settings.wide, |c| !c.narrow)
    }

    fn tones(&self) -> (u16, u16) {
        match self.active_ch() {
            Some(c) => (c.rx_tone, c.tx_tone),
            None => (
                channels::tone_code(self.settings.rx_tone),
                channels::tone_code(self.settings.tx_tone),
            ),
        }
    }

    /// Program everything for the active side and (re)enter RX.
    fn apply_active(&mut self, syst: &mut SYST) {
        let (rt, tt) = self.tones();
        self.radio.set_frequency(self.rx_hz());
        self.radio.set_tx_frequency(self.tx_hz());
        self.radio.set_power(power_of(self.tx_power_idx()));
        self.radio.set_wide_bandwidth(self.wide());
        self.radio.set_subaudio_rx(subaudio(rt));
        self.radio.set_subaudio_tx(subaudio(tt));
        self.am = is_air(self.rx_hz());
        self.radio.set_modulation(if self.am { Modulation::Am } else { Modulation::Fm });
        self.radio.enter_rx(syst);
        self.audio_open = false;
    }

    /// Fast retune of the RX frequency (VFO stepping, scan).
    fn retune(&mut self, syst: &mut SYST) {
        if is_air(self.rx_hz()) != self.am {
            self.apply_active(syst);
            return;
        }
        self.radio.set_tx_frequency(self.tx_hz());
        self.radio.retune_rx(syst, self.rx_hz(), self.wide());
    }

    fn mark_dirty(&mut self) {
        self.save_due_ms = Some(now_ms().wrapping_add(SAVE_DELAY_MS));
    }

    fn flash_msg(&mut self, m: &'static str) {
        self.msg = Some(m);
        self.msg_until_ms = now_ms().wrapping_add(MSG_MS);
    }

    pub fn shutdown(&mut self, syst: &mut SYST) {
        if self.transmitting {
            self.radio.end_tx(syst);
            self.transmitting = false;
        }
        if self.screen == Screen::Fm {
            self.fm_radio.power_off(syst);
        }
        self.radio.rf_off(syst);
        if self.save_due_ms.is_some() {
            self.settings.save(&mut self.cal.nor);
            self.save_due_ms = None;
        }
    }

    pub fn prepare_for_pc(&mut self, syst: &mut SYST) {
        self.shutdown(syst);
    }

    // ---- status values for the UI ----

    fn sample_battery(&mut self) {
        self.batt[self.batt_idx] = self.radio.read_battery_raw();
        self.batt_idx = (self.batt_idx + 1) % self.batt.len();
    }

    pub fn batt_raw(&self) -> u16 {
        (self.batt.iter().map(|&v| v as u32).sum::<u32>() / self.batt.len() as u32) as u16
    }

    pub fn battery_cv(&self) -> u32 {
        let avg: u32 = self.batt.iter().map(|&v| v as u32).sum::<u32>() / self.batt.len() as u32;
        avg * BATT_REF_CV / self.settings.battery_cal_raw.max(1) as u32
    }

    pub fn uptime_s(&self) -> u32 {
        now_ms() / 1000
    }

    pub fn rssi_dbm(&self) -> i32 {
        self.rssi_raw as i32 - RSSI_DBM_BASE
    }

    pub fn tx_remaining_s(&self) -> u32 {
        TOT_MS.saturating_sub(now_ms().wrapping_sub(self.tx_start_ms)) / 1000
    }

    pub fn stopwatch_ms(&self) -> u32 {
        if self.sw_running {
            self.sw_base + now_ms().wrapping_sub(self.sw_start)
        } else {
            self.sw_base
        }
    }

    pub fn backlight_on(&self) -> bool {
        let t = self.settings.backlight_s as u32;
        t == 0
            || self.transmitting
            || self.audio_open
            || matches!(self.screen, Screen::Scan | Screen::Spectrum | Screen::Timer)
            || now_ms().wrapping_sub(self.last_activity_ms) < t * 1000
    }

    pub fn show_full_rx(&self) -> bool {
        matches!(self.screen, Screen::Home | Screen::Entry)
            && self.settings.rx_display == RxDisplay::FullScreen
            && self.audio_open
            && !self.transmitting
    }

    /// Current stored value of a setting, as a choice index.
    pub fn setting_value(&self, it: Setting) -> u8 {
        let s = &self.settings;
        match it {
            Setting::Squelch => s.squelch,
            Setting::Step => s.step_idx,
            Setting::Power => self.tx_power_idx(),
            Setting::TxLock => s.tx_lock,
            Setting::Bandwidth => s.wide as u8,
            Setting::RxTone => s.rx_tone,
            Setting::TxTone => s.tx_tone,
            Setting::Shift => s.shift,
            Setting::Offset => s.offset_idx,
            Setting::Beep => s.beep as u8,
            Setting::Theme => s.theme,
            Setting::RxView => (s.rx_display == RxDisplay::FullScreen) as u8,
            Setting::StatusInfo => (s.status_info == StatusInfo::Uptime) as u8,
            Setting::Backlight => BACKLIGHT_CHOICES
                .iter()
                .position(|&b| b == s.backlight_s)
                .unwrap_or(3) as u8,
        }
    }

    fn set_setting(&mut self, syst: &mut SYST, it: Setting, v: u8) {
        let s = &mut self.settings;
        match it {
            Setting::Squelch => {
                s.squelch = v.min(9);
                self.radio.set_sql_level(syst, s.squelch);
            }
            Setting::Step => s.step_idx = v,
            Setting::Power => {
                // Channel mode: the power belongs to the channel, so store it there.
                let side = self.side();
                if let Some(mut c) = self.ch[side] {
                    c.power = 2 - v.min(2);
                    channels::write(&mut self.cal.nor, self.settings.slot[side], &c);
                    self.ch[side] = Some(c);
                } else {
                    self.settings.power = power_of(v);
                }
                self.radio.set_power(power_of(v));
            }
            Setting::TxLock => {
                self.settings.tx_lock = v;
                self.radio.set_tx_allowed(BandLock::from_u8(v).tx_ranges());
            }
            Setting::Bandwidth => s.wide = v == 1,
            Setting::RxTone => s.rx_tone = v,
            Setting::TxTone => s.tx_tone = v,
            Setting::Shift => s.shift = v,
            Setting::Offset => s.offset_idx = v,
            Setting::Beep => {
                s.beep = v == 1;
                self.radio.set_beeps_enabled(s.beep);
            }
            Setting::Theme => s.theme = v,
            Setting::RxView => {
                s.rx_display = if v == 1 { RxDisplay::FullScreen } else { RxDisplay::RssiBar }
            }
            Setting::StatusInfo => {
                s.status_info = if v == 1 { StatusInfo::Uptime } else { StatusInfo::Voltage }
            }
            Setting::Backlight => s.backlight_s = BACKLIGHT_CHOICES[v as usize % BACKLIGHT_CHOICES.len()],
        }
        if matches!(it, Setting::Bandwidth | Setting::RxTone | Setting::TxTone | Setting::Shift | Setting::Offset) {
            self.apply_active(syst);
        }
        self.mark_dirty();
    }

    // ---- periodic work ----

    pub fn poll_radio(&mut self, syst: &mut SYST) {
        if self.transmitting {
            return;
        }
        match self.screen {
            Screen::Fm => return,
            Screen::Spectrum => return self.poll_spectrum(syst),
            _ => {}
        }
        self.audio_open = self.radio.poll_squelch(syst, 2);
        self.rssi_div = self.rssi_div.wrapping_add(1);
        if self.rssi_div % 3 == 0 {
            self.rssi_raw = self.radio.rssi(syst) as u8;
        }
        if self.screen == Screen::Scan {
            self.poll_scan(syst);
        }
    }

    fn poll_scan(&mut self, syst: &mut SYST) {
        if self.scan_paused {
            return;
        }
        let now = now_ms();
        if self.audio_open {
            self.scan_hold_until = now.wrapping_add(SCAN_RESUME_MS).max(1);
            let f = self.rx_hz();
            if self.nhits == 0 || self.hits[0] != f {
                self.hits = [f, self.hits[0], self.hits[1]];
                self.nhits = (self.nhits + 1).min(3);
            }
            return;
        }
        if self.scan_hold_until != 0 {
            if (now.wrapping_sub(self.scan_hold_until) as i32) < 0 {
                return;
            }
            self.scan_hold_until = 0;
        }
        if self.scan_settle > 0 {
            self.scan_settle -= 1;
            return;
        }
        self.scan_step(syst);
        self.scan_settle = 3;
    }

    fn scan_step(&mut self, syst: &mut SYST) {
        let s = self.side();
        if self.settings.mr[s] {
            if let Some(n) = self.index.step(self.settings.slot[s], self.scan_up) {
                self.load_slot(syst, n);
            }
        } else {
            let f = self.settings.freq();
            let step = self.settings.step_hz();
            let Some(b) = band_of(f) else { return };
            let mut n = if self.scan_up { f + step } else { f.saturating_sub(step) };
            if n > b.high_hz {
                n = b.low_hz;
            } else if n < b.low_hz {
                n = b.high_hz - (b.high_hz - b.low_hz) % step;
            }
            self.settings.set_freq(n);
            self.retune(syst);
        }
    }

    fn poll_spectrum(&mut self, syst: &mut SYST) {
        let step = STEPS_HZ[self.spec_step_idx as usize % STEPS_HZ.len()];
        let i = self.spec_i as u32;
        let f = (self.spec_center + i * step).wrapping_sub(step * SPEC_BINS as u32 / 2);
        if !self.spec_phase {
            if rx_allowed(f) {
                self.radio.retune_rx(syst, f, self.wide());
                self.spec_phase = true;
            } else {
                self.spec[i as usize] = 0;
                self.spec_i = (self.spec_i + 1) % SPEC_BINS as u8;
            }
        } else {
            let r = self.radio.rssi(syst) as i32 - RSSI_DBM_BASE; // dBm
            self.spec[i as usize] = (r + 130).clamp(0, 80) as u8;
            self.spec_phase = false;
            self.spec_i = (self.spec_i + 1) % SPEC_BINS as u8;
        }
    }

    pub fn poll_timers(&mut self, syst: &mut SYST) {
        let now = now_ms();
        if self.transmitting && now.wrapping_sub(self.tx_start_ms) >= TOT_MS {
            self.radio.end_tx(syst);
            self.transmitting = false;
            self.tot_latched = true;
            self.flash_msg("TX TIMEOUT");
        }
        if self.msg.is_some() && (now.wrapping_sub(self.msg_until_ms) as i32) >= 0 {
            self.msg = None;
        }
        if let Some(due) = self.save_due_ms {
            if !self.transmitting && (now.wrapping_sub(due) as i32) >= 0 {
                self.settings.save(&mut self.cal.nor);
                self.save_due_ms = None;
            }
        }
        if now % 1000 < 10 {
            self.sample_battery();
        }
    }

    pub fn poll_ptt(&mut self, syst: &mut SYST) {
        if self.uart_busy() {
            return;
        }
        match self.radio.poll_ptt() {
            Some(true) => {
                self.last_activity_ms = now_ms();
                self.start_tx(syst);
            }
            Some(false) => {
                self.tot_latched = false;
                self.stop_tx(syst);
            }
            None => {}
        }
    }

    fn stop_tx(&mut self, syst: &mut SYST) {
        if self.transmitting {
            self.radio.end_tx(syst);
            self.transmitting = false;
            self.audio_open = false;
        }
    }

    fn start_tx(&mut self, syst: &mut SYST) {
        if self.transmitting || self.tot_latched {
            return;
        }
        match self.screen {
            Screen::Entry => {
                self.screen = Screen::Home;
                self.entry_len = 0;
            }
            Screen::Scan => self.screen = Screen::Home,
            Screen::Fm | Screen::Spectrum => self.leave_special(syst),
            _ => {}
        }
        let f = self.tx_hz();
        if is_air(f) || !BandLock::from_u8(self.settings.tx_lock).tx_ranges().allows(f) {
            self.flash_msg("TX: OUT OF BAND");
            return;
        }
        if !self.cal_ok {
            self.flash_msg("TX: NO CALIBRATION");
            return;
        }
        self.radio.set_frequency(self.rx_hz());
        self.radio.set_tx_frequency(f);
        let p = power_of(self.tx_power_idx());
        self.radio.set_power(p);
        if !self.radio.apply_pa_calibration(&mut self.cal, f, p) {
            self.flash_msg("TX: NO PA CAL");
            return;
        }
        if self.radio.enter_tx(syst) {
            self.transmitting = true;
            self.tx_start_ms = now_ms();
        } else {
            self.flash_msg("TX REFUSED");
        }
    }

    pub fn poll_keys(&mut self, syst: &mut SYST) {
        self.keypad.poll(syst);
        while let Some(ev) = self.keypad.pop_event() {
            self.last_activity_ms = now_ms();
            if self.transmitting {
                continue;
            }
            self.on_key(syst, ev);
        }
    }

    fn beep(&mut self, syst: &mut SYST) {
        if self.settings.beep && self.screen != Screen::Fm {
            self.radio.play_beep(syst);
        }
    }

    // ---- VFO / channel actions ----

    fn step_freq(&mut self, syst: &mut SYST, up: bool) {
        let s = self.side();
        if self.settings.mr[s] {
            if let Some(n) = self.index.step(self.settings.slot[s], up) {
                self.load_slot(syst, n);
                self.mark_dirty();
            }
            return;
        }
        let step = self.settings.step_hz();
        let f = self.settings.freq();
        let snapped = f - f % step;
        let next = if up {
            snapped + step
        } else if snapped == f {
            f.saturating_sub(step)
        } else {
            snapped
        };
        if rx_allowed(next) {
            self.settings.set_freq(next);
            self.retune(syst);
            self.mark_dirty();
        }
    }

    /// Put channel `slot` on the active side (MR mode).
    fn load_slot(&mut self, syst: &mut SYST, slot: u16) -> bool {
        let Some(c) = channels::read(&mut self.cal.nor, slot) else { return false };
        let s = self.side();
        self.ch[s] = Some(c);
        self.settings.slot[s] = slot;
        self.settings.mr[s] = true;
        self.apply_active(syst);
        true
    }

    fn toggle_mr(&mut self, syst: &mut SYST) {
        let s = self.side();
        if self.settings.mr[s] {
            self.settings.mr[s] = false;
            self.apply_active(syst);
        } else {
            let slot = self.settings.slot[s];
            let slot = if self.index.has(slot) { Some(slot) } else { self.index.step(slot, true) };
            match slot {
                Some(n) => {
                    self.load_slot(syst, n);
                }
                None => {
                    self.flash_msg("NO CHANNELS YET");
                    return;
                }
            }
        }
        self.mark_dirty();
    }

    fn apply_entry(&mut self, syst: &mut SYST) {
        let mut v: u32 = 0;
        let mr = self.settings.mr[self.side()];
        // channel: the number as typed; frequency: pad with zeros (1455 -> 145.500)
        let n = if mr { self.entry_len as usize } else { 6 };
        for i in 0..n {
            let d = if (i as u8) < self.entry_len { self.entry[i] as u32 } else { 0 };
            v = v * 10 + d;
        }
        self.entry_len = 0;
        self.screen = Screen::Home;
        if mr {
            // typed number is the slot number as shown (CH 001 = slot 1)
            let slot = v as u16;
            if !self.index.has(slot) || !self.load_slot(syst, slot) {
                self.flash_msg("EMPTY CHANNEL");
            } else {
                self.mark_dirty();
            }
            return;
        }
        let hz = v * 1000;
        if rx_allowed(hz) {
            self.settings.set_freq(hz);
            self.apply_active(syst);
            self.mark_dirty();
        } else {
            self.flash_msg("OUT OF RANGE");
        }
    }

    /// Store the active side's current setup into the first free slot.
    fn store_active(&mut self) {
        let Some(slot) = self.index.first_free() else {
            self.flash_msg("MEMORY FULL");
            return;
        };
        let (rt, tt) = self.tones();
        let c = Channel {
            rx_hz: self.rx_hz(),
            tx_hz: self.tx_hz(),
            rx_tone: rt,
            tx_tone: tt,
            power: 2 - self.tx_power_idx().min(2),
            narrow: !self.wide(),
            name: self.active_ch().map_or([0xFF; 12], |c| c.name),
        };
        channels::write(&mut self.cal.nor, slot, &c);
        self.index.set(slot, true);
        self.list_idx = self.index.rank(slot) + 1;
        self.refresh_rows();
        self.flash_msg("CHANNEL SAVED");
    }

    fn delete_slot(&mut self, slot: u16) {
        channels::delete(&mut self.cal.nor, slot);
        self.index.set(slot, false);
        for s in 0..2 {
            if self.settings.slot[s] == slot && self.settings.mr[s] {
                self.settings.mr[s] = false;
                self.ch[s] = None;
            }
        }
        self.mark_dirty();
        self.flash_msg("CHANNEL DELETED");
    }

    /// Refill the cached rows of the channel list / NOR viewer.
    fn refresh_rows(&mut self) {
        match self.screen {
            Screen::List(ListKind::Channels) => {
                let len = self.index.count + 1;
                let top = ui::list_top(len, self.list_idx);
                for r in 0..7u16 {
                    let i = top + r;
                    self.ch_rows[r as usize] = if i == 0 || i >= len {
                        None
                    } else {
                        self.index.nth(i - 1).and_then(|slot| {
                            channels::read(&mut self.cal.nor, slot).map(|c| ChRow { slot, rx_hz: c.rx_hz, name: c.name })
                        })
                    };
                }
            }
            Screen::List(ListKind::Nor) => {
                for r in 0..7u32 {
                    let mut b = [0u8; NOR_ROW as usize];
                    self.cal.nor.read_bytes(self.nor_addr + r * NOR_ROW, &mut b);
                    self.nor_rows[r as usize] = b;
                }
            }
            _ => {}
        }
    }

    fn toggle_torch(&mut self) {
        self.flashlight.toggle();
        self.torch = !self.torch;
    }

    fn list_len(&self, k: ListKind) -> u16 {
        match k {
            ListKind::Radio | ListKind::Display => settings_of(k).len() as u16,
            ListKind::Weather => WX_FREQS.len() as u16,
            ListKind::Info => INFO_ROWS,
            ListKind::Channels => self.index.count + 1,
            ListKind::Nor | ListKind::Uart | ListKind::Regs => 7,
            ListKind::Dev => dev::DEV_ROWS,
        }
    }

    // ---- entering / leaving screens ----

    fn open_list(&mut self, k: ListKind, idx: u16) {
        self.list_idx = idx;
        self.del_armed = None;
        self.screen = Screen::List(k);
        self.refresh_rows();
    }

    fn start_scan(&mut self) {
        self.screen = Screen::Scan;
        self.scan_paused = false;
        self.scan_hold_until = 0;
        self.scan_settle = 0;
    }

    fn enter_fm(&mut self, syst: &mut SYST) {
        self.screen = Screen::Fm;
        self.audio_open = false;
        self.radio.park_for_fm(syst);
        self.fm_radio.tune_khz(syst, self.settings.fm as u32 * 100);
        self.radio.set_speaker(true);
        self.fm_preset = self.settings.fm_presets.iter().position(|&p| p == self.settings.fm).unwrap_or(0) as u8;
    }

    fn enter_spectrum(&mut self) {
        self.screen = Screen::Spectrum;
        self.spec_center = self.rx_hz();
        self.spec = [0; SPEC_BINS];
        self.spec_i = 0;
        self.spec_phase = false;
        self.radio.set_speaker(false);
    }

    /// Leave FM / spectrum: give the receiver back to the active side.
    fn leave_special(&mut self, syst: &mut SYST) {
        if self.screen == Screen::Fm {
            self.fm_radio.power_off(syst);
            self.radio.set_speaker(false);
        }
        self.screen = Screen::Menu;
        self.apply_active(syst);
    }

    fn open_menu(&mut self, syst: &mut SYST, i: u8) {
        match i {
            item::CHANNEL => {
                let s = self.side();
                let idx = if self.settings.mr[s] { self.index.rank(self.settings.slot[s]) + 1 } else { 0 };
                self.open_list(ListKind::Channels, idx);
            }
            item::SCAN => self.start_scan(),
            item::RADIO => self.open_list(ListKind::Radio, 0),
            item::DISPLAY => self.open_list(ListKind::Display, 0),
            item::FM => self.enter_fm(syst),
            item::WEATHER => {
                let f = self.rx_hz();
                let i = WX_FREQS.iter().position(|&w| w == f).unwrap_or(0) as u16;
                self.open_list(ListKind::Weather, i);
            }
            item::DTMF => self.screen = Screen::Dtmf,
            item::TIMER => self.screen = Screen::Timer,
            item::INFO => self.open_list(ListKind::Info, 0),
            item::DEV => self.open_dev(0),
            item::TORCH => {
                self.toggle_torch();
                self.flash_msg(if self.torch { "TORCH ON" } else { "TORCH OFF" });
            }
            item::SPECTRUM => self.enter_spectrum(),
            item::COPY => self.flash_msg("FREQ COPY: NOT YET"),
            _ => {}
        }
    }

    // ---- keys ----

    fn on_key(&mut self, syst: &mut SYST, ev: KeyEvent) {
        use KeyEventKind::{Long, Press, Repeat, Single};
        let digit = match ev.key {
            KeyId::Digit0 => Some(0),
            KeyId::Digit1 => Some(1),
            KeyId::Digit2 => Some(2),
            KeyId::Digit3 => Some(3),
            KeyId::Digit4 => Some(4),
            KeyId::Digit5 => Some(5),
            KeyId::Digit6 => Some(6),
            KeyId::Digit7 => Some(7),
            KeyId::Digit8 => Some(8),
            KeyId::Digit9 => Some(9),
            _ => None,
        };

        self.note_key(ev.key, ev.kind as u8);
        if self.locked {
            if ev.key == KeyId::Pound && ev.kind == Long {
                self.locked = false;
                self.flash_msg("UNLOCKED");
            } else if ev.kind == Single {
                self.flash_msg("LOCKED: HOLD #");
            }
            return;
        }

        let nav = matches!(ev.kind, Press | Repeat) && matches!(ev.key, KeyId::Up | KeyId::Down);
        // One beep per key, when it goes down (never again on release).
        if ev.kind == Press {
            self.beep(syst);
        }
        if ev.kind != Single && !nav && ev.kind != Long {
            return;
        }
        let up = ev.key == KeyId::Up;
        let single = ev.kind == Single;

        match self.screen {
            Screen::Home => self.key_home(syst, ev.key, ev.kind, nav, up, digit),
            Screen::Entry => {
                if nav || !single {
                    return;
                }
                let max = if self.settings.mr[self.side()] { 3 } else { 6 };
                if let Some(d) = digit {
                    if (self.entry_len as usize) < max {
                        self.entry[self.entry_len as usize] = d;
                        self.entry_len += 1;
                    }
                    if self.entry_len as usize == max {
                        self.apply_entry(syst);
                    }
                    return;
                }
                match ev.key {
                    KeyId::Menu => self.apply_entry(syst),
                    KeyId::Asterisk => {
                        self.entry_len = self.entry_len.saturating_sub(1);
                        if self.entry_len == 0 {
                            self.screen = Screen::Home;
                        }
                    }
                    KeyId::Exit => {
                        self.entry_len = 0;
                        self.screen = Screen::Home;
                    }
                    _ => {}
                }
            }
            Screen::Menu => {
                let n = ui::MENU.len() as u8;
                let pg = ui::MENU_PAGE;
                if nav {
                    self.menu_idx = if up { (self.menu_idx + n - 1) % n } else { (self.menu_idx + 1) % n };
                    return;
                }
                if !single {
                    return;
                }
                if let Some(d) = digit {
                    let i = (self.menu_idx / pg) * pg + d.wrapping_sub(1);
                    if (1..=pg).contains(&d) && i < n {
                        self.menu_idx = i;
                        self.open_menu(syst, i);
                    }
                    return;
                }
                let pages = (n + pg - 1) / pg;
                match ev.key {
                    KeyId::Menu => self.open_menu(syst, self.menu_idx),
                    KeyId::Pound => self.menu_idx = ((self.menu_idx / pg + 1) % pages) * pg,
                    KeyId::Asterisk => self.menu_idx = ((self.menu_idx / pg + pages - 1) % pages) * pg,
                    KeyId::Exit => self.screen = Screen::Home,
                    _ => {}
                }
                if self.menu_idx >= n {
                    self.menu_idx = n - 1;
                }
            }
            Screen::List(k) => self.key_list(syst, k, ev.key, nav, up, single),
            Screen::Edit(k) => {
                let it = settings_of(k)[self.list_idx as usize];
                let n = it.choices().max(1);
                if nav {
                    self.edit_val = if up { (self.edit_val + 1) % n } else { (self.edit_val + n - 1) % n };
                    return;
                }
                if !single {
                    return;
                }
                match ev.key {
                    KeyId::Menu => {
                        self.set_setting(syst, it, self.edit_val);
                        // Confirmed edits are written now, not 3 s later.
                        self.settings.save(&mut self.cal.nor);
                        self.save_due_ms = None;
                        self.screen = Screen::List(k);
                    }
                    KeyId::Exit => self.screen = Screen::List(k),
                    _ => {}
                }
            }
            Screen::Scan => {
                if nav {
                    self.scan_up = up;
                    self.scan_hold_until = 0;
                    self.scan_step(syst);
                    return;
                }
                if !single {
                    return;
                }
                match ev.key {
                    KeyId::Menu => self.scan_paused = !self.scan_paused,
                    KeyId::Exit | KeyId::Asterisk => {
                        self.screen = Screen::Home;
                        self.mark_dirty();
                    }
                    _ => {}
                }
            }
            Screen::Fm => self.key_fm(syst, ev.key, ev.kind, nav, up, digit),
            Screen::Dtmf => {
                if !single {
                    return;
                }
                if let Some(c) = dtmf_code(ev.key) {
                    self.dtmf.ch(match c {
                        14 => b'*',
                        15 => b'#',
                        d => b'0' + d,
                    });
                    return;
                }
                match ev.key {
                    KeyId::Menu => self.send_dtmf(syst),
                    KeyId::Exit => {
                        if self.dtmf.as_str().is_empty() {
                            self.screen = Screen::Menu;
                        } else {
                            self.dtmf = Buf::new();
                        }
                    }
                    _ => {}
                }
            }
            Screen::Timer => {
                if !single {
                    return;
                }
                match ev.key {
                    KeyId::Menu => {
                        if self.sw_running {
                            self.sw_base = self.stopwatch_ms();
                            self.sw_running = false;
                        } else {
                            self.sw_start = now_ms();
                            self.sw_running = true;
                        }
                    }
                    KeyId::Asterisk if self.sw_running => {
                        self.laps = [self.stopwatch_ms(), self.laps[0]];
                        self.nlaps = (self.nlaps + 1).min(2);
                    }
                    KeyId::Exit => {
                        if self.sw_running || self.sw_base > 0 {
                            self.sw_running = false;
                            self.sw_base = 0;
                            self.nlaps = 0;
                        } else {
                            self.screen = Screen::Menu;
                        }
                    }
                    _ => {}
                }
            }
            Screen::Spectrum => {
                let step = STEPS_HZ[self.spec_step_idx as usize % STEPS_HZ.len()];
                if nav {
                    let d = step * 10;
                    self.spec_center = if up { self.spec_center + d } else { self.spec_center.saturating_sub(d) };
                    self.spec = [0; SPEC_BINS];
                    return;
                }
                if !single {
                    return;
                }
                match ev.key {
                    KeyId::Asterisk | KeyId::Pound => {
                        let n = STEPS_HZ.len() as u8;
                        self.spec_step_idx = if ev.key == KeyId::Pound {
                            (self.spec_step_idx + 1) % n
                        } else {
                            (self.spec_step_idx + n - 1) % n
                        };
                        self.spec = [0; SPEC_BINS];
                    }
                    KeyId::Menu => {
                        // tune the VFO to the strongest bin
                        let (mut bi, mut bv) = (SPEC_BINS / 2, 0);
                        for (i, &v) in self.spec.iter().enumerate() {
                            if v > bv {
                                bv = v;
                                bi = i;
                            }
                        }
                        let f = (self.spec_center + bi as u32 * step).wrapping_sub(step * SPEC_BINS as u32 / 2);
                        let s = self.side();
                        if rx_allowed(f) {
                            self.settings.mr[s] = false;
                            self.settings.set_freq(f);
                            self.mark_dirty();
                        }
                        self.leave_special(syst);
                        self.screen = Screen::Home;
                    }
                    KeyId::Exit => self.leave_special(syst),
                    _ => {}
                }
            }
        }
    }

    fn key_home(
        &mut self,
        syst: &mut SYST,
        key: KeyId,
        kind: KeyEventKind,
        nav: bool,
        up: bool,
        digit: Option<u8>,
    ) {
        if nav {
            self.step_freq(syst, up);
            return;
        }
        if kind == KeyEventKind::Long {
            if key == KeyId::Pound {
                self.locked = true;
                self.flash_msg("KEYS LOCKED");
            }
            return;
        }
        if let Some(d) = digit {
            self.entry[0] = d;
            self.entry_len = 1;
            self.screen = Screen::Entry;
            return;
        }
        match key {
            KeyId::Menu => self.screen = Screen::Menu,
            KeyId::Pound => {
                let v = (self.tx_power_idx() + 1) % 3;
                self.set_setting(syst, Setting::Power, v);
            }
            KeyId::Ab => {
                self.settings.active ^= 1;
                self.apply_active(syst);
                self.mark_dirty();
            }
            KeyId::Vm => self.toggle_mr(syst),
            KeyId::Band => {
                let s = self.side();
                self.settings.mr[s] = false;
                let f = self.settings.freq();
                let i = BAND_PRESETS.iter().position(|&b| b > f).unwrap_or(0);
                self.settings.set_freq(BAND_PRESETS[i]);
                self.apply_active(syst);
                self.mark_dirty();
            }
            KeyId::Asterisk => self.start_scan(),
            KeyId::Side1 => {
                self.monitor = !self.monitor;
                self.radio.set_monitor(self.monitor);
            }
            KeyId::Side2 => self.toggle_torch(),
            KeyId::Exit => self.msg = None,
            _ => {}
        }
    }

    fn key_list(&mut self, syst: &mut SYST, k: ListKind, key: KeyId, nav: bool, up: bool, single: bool) {
        if self.key_dev(syst, k, key, nav, up, single) {
            return;
        }
        let n = self.list_len(k);
        if k == ListKind::Nor {
            if nav {
                self.nor_addr = if up { self.nor_addr.saturating_sub(NOR_ROW) } else { (self.nor_addr + NOR_ROW).min(0x1F_FFE4) };
                self.refresh_rows();
                return;
            }
            if !single {
                return;
            }
            match key {
                KeyId::Pound => self.nor_addr = (self.nor_addr + 0x100).min(0x1F_FFE4),
                KeyId::Asterisk => self.nor_addr = self.nor_addr.saturating_sub(0x100),
                KeyId::Menu => {
                    self.nor_mark = (self.nor_mark + 1) % NOR_MARKS.len() as u8;
                    self.nor_addr = NOR_MARKS[self.nor_mark as usize];
                }
                KeyId::Exit => self.open_dev(0),
                _ => {}
            }
            self.refresh_rows();
            return;
        }
        if nav {
            if k != ListKind::Info && n > 0 {
                self.list_idx = if up { (self.list_idx + n - 1) % n } else { (self.list_idx + 1) % n };
                self.del_armed = None;
                self.refresh_rows();
            }
            return;
        }
        if !single {
            return;
        }
        match key {
            KeyId::Menu => match k {
                ListKind::Radio | ListKind::Display => {
                    let it = settings_of(k)[self.list_idx as usize];
                    self.edit_val = self.setting_value(it);
                    self.screen = Screen::Edit(k);
                }
                ListKind::Weather => {
                    let s = self.side();
                    self.settings.mr[s] = false;
                    self.settings.set_freq(WX_FREQS[self.list_idx as usize]);
                    self.apply_active(syst);
                    self.mark_dirty();
                    self.screen = Screen::Home;
                }
                ListKind::Channels => {
                    if self.list_idx == 0 {
                        self.store_active();
                    } else if let Some(slot) = self.index.nth(self.list_idx - 1) {
                        self.load_slot(syst, slot);
                        self.mark_dirty();
                        self.screen = Screen::Home;
                    }
                }
                _ => {}
            },
            KeyId::Asterisk if k == ListKind::Channels && self.list_idx > 0 => {
                if let Some(slot) = self.index.nth(self.list_idx - 1) {
                    if self.del_armed == Some(slot) {
                        self.del_armed = None;
                        self.delete_slot(slot);
                        self.list_idx = self.list_idx.min(self.index.count);
                        self.refresh_rows();
                    } else {
                        self.del_armed = Some(slot);
                        self.flash_msg("PRESS * AGAIN: DELETE");
                    }
                }
            }
            KeyId::Exit => self.screen = Screen::Menu,
            _ => {}
        }
    }

    fn key_fm(&mut self, syst: &mut SYST, key: KeyId, kind: KeyEventKind, nav: bool, up: bool, digit: Option<u8>) {
        let tune = |app: &mut Self, syst: &mut SYST, f: u16| {
            app.settings.fm = f.clamp(760, 1080);
            app.fm_radio.tune_khz(syst, app.settings.fm as u32 * 100);
            app.mark_dirty();
        };
        if nav {
            let f = if up { self.settings.fm + 1 } else { self.settings.fm - 1 };
            tune(self, syst, f);
            return;
        }
        if kind == KeyEventKind::Long {
            if key == KeyId::Digit0 {
                self.settings.fm_presets[self.fm_preset as usize % 4] = self.settings.fm;
                self.mark_dirty();
                self.flash_msg("PRESET SAVED");
            }
            return;
        }
        if kind != KeyEventKind::Single {
            return;
        }
        if let Some(d @ 1..=4) = digit {
            self.fm_preset = d - 1;
            tune(self, syst, self.settings.fm_presets[(d - 1) as usize]);
            return;
        }
        match key {
            KeyId::Menu => {
                self.fm_preset = (self.fm_preset + 1) % 4;
                tune(self, syst, self.settings.fm_presets[self.fm_preset as usize]);
            }
            KeyId::Asterisk | KeyId::Pound => {
                self.fm_radio.seek(syst, key == KeyId::Pound);
                let khz = self.fm_radio.tuned_frequency_khz(syst);
                self.settings.fm = ((khz / 100) as u16).clamp(760, 1080);
                self.mark_dirty();
            }
            KeyId::Exit => self.leave_special(syst),
            _ => {}
        }
    }

    fn send_dtmf(&mut self, syst: &mut SYST) {
        let mut codes = [0u8; 16];
        let mut n = 0;
        for b in self.dtmf.as_str().bytes() {
            codes[n] = match b {
                b'*' => 14,
                b'#' => 15,
                d => d - b'0',
            };
            n += 1;
        }
        if n == 0 {
            return;
        }
        let back = self.screen;
        self.start_tx(syst);
        if self.transmitting {
            self.radio.send_dtmf_digits(syst, &codes[..n]);
            self.stop_tx(syst);
            self.flash_msg("TONES SENT");
        }
        self.screen = back;
    }
}
