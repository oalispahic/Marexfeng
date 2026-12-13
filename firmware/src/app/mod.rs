//! Marex MVP application state machine: single VFO, frequency entry,
//! scrollable menu, NOAA weather presets, TX guarded by band + calibration.

use cortex_m::peripheral::SYST;

use crate::cal::Calibration;
use crate::device::flashlight::Flashlight;
use crate::device::keypad::{KeyEvent, KeyEventKind, KeyId, Keypad};
use crate::device::radio::{FreqRange, FreqRanges, Power, Radio};
use crate::hal::uptime;
use crate::fmt::Buf;
use crate::settings::{RxDisplay, Settings, StatusInfo, STEPS_HZ};
use crate::ui;

mod view;

/// EU (IARU R1) amateur allocations this radio can reach. TX is refused
/// anywhere else.
const TX_BANDS: [FreqRange; 2] = [
    FreqRange { low_hz: 144_000_000, high_hz: 146_000_000 },
    FreqRange { low_hz: 430_000_000, high_hz: 440_000_000 },
];
/// RX tuning windows for the MVP (FM only).
const RX_BANDS: [FreqRange; 3] = [
    FreqRange { low_hz: 136_000_000, high_hz: 174_000_000 },
    FreqRange { low_hz: 220_000_000, high_hz: 260_000_000 },
    FreqRange { low_hz: 400_000_000, high_hz: 520_000_000 },
];
const TOT_MS: u32 = 180_000;
const SAVE_DELAY_MS: u32 = 3_000;
const MSG_MS: u32 = 1_500;
const BATT_REF_CV: u32 = 760;
pub const RSSI_DBM_BASE: i32 = 170;

pub const WX_FREQS: [u32; 7] = [
    162_550_000, 162_400_000, 162_475_000, 162_425_000, 162_450_000, 162_500_000, 162_525_000,
];
pub const BACKLIGHT_CHOICES: [u8; 6] = [0, 5, 10, 15, 30, 60];
/// BAND key presets (design: 145.5 / 223.5 / 433.5).
const BAND_PRESETS: [u32; 3] = [145_500_000, 223_500_000, 433_500_000];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ListKind {
    Radio,
    Display,
    Weather,
    Info,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Home,
    Entry,
    Menu,
    List(ListKind),
    Edit(ListKind),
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
    Beep,
    Theme,
    RxView,
    StatusInfo,
    Backlight,
}

const RADIO_SET: [Setting; 5] =
    [Setting::Squelch, Setting::Step, Setting::Power, Setting::Bandwidth, Setting::Beep];
const DISPLAY_SET: [Setting; 4] =
    [Setting::Theme, Setting::RxView, Setting::StatusInfo, Setting::Backlight];
const INFO_ROWS: u8 = 7;

impl Setting {
    pub fn code(self) -> &'static str {
        match self {
            Setting::Squelch => "SQL",
            Setting::Step => "STEP",
            Setting::Power => "TXP",
            Setting::Bandwidth => "W/N",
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
            Setting::Beep => "Key beep",
            Setting::Theme => "Theme",
            Setting::RxView => "RX view",
            Setting::StatusInfo => "Status bar",
            Setting::Backlight => "Backlight",
        }
    }

    /// Full name, shown above the value when editing.
    pub fn name(self) -> &'static str {
        match self {
            Setting::Squelch => "Squelch level",
            Setting::Step => "Tuning step",
            Setting::Power => "TX power",
            Setting::Bandwidth => "Bandwidth",
            Setting::Beep => "Key beep",
            Setting::Theme => "Colour theme",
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
            Setting::Beep => "Tone on every key press",
            Setting::Theme => "Screen colour, like an LCD backlight tint",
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
            Setting::Theme => crate::ui::theme::THEMES.len() as u8,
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
                b.s(["5K", "6.25K", "10K", "12.5K", "25K", "100K"][v % 6]);
            }
            Setting::Power => {
                b.s(["LOW", "MID", "HIGH"][v % 3]);
            }
            Setting::Bandwidth => {
                b.s(["NARROW", "WIDE"][v % 2]);
            }
            Setting::Beep => {
                b.s(["OFF", "ON"][v % 2]);
            }
            Setting::Theme => {
                b.s(crate::ui::theme::THEME_NAMES[v % crate::ui::theme::THEME_NAMES.len()]);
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
        144_000_000..=146_000_000 => "2M",
        162_400_000..=162_550_000 => "WEATHER",
        156_000_000..=162_399_999 => "MARINE",
        136_000_000..=174_000_000 => "VHF",
        220_000_000..=260_000_000 => "1.25M",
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

pub fn rx_allowed(hz: u32) -> bool {
    RX_BANDS.iter().any(|r| r.contains(hz))
}

fn now_ms() -> u32 {
    uptime::now32() / 10
}

pub struct App<'a> {
    radio: Radio<'a>,
    keypad: Keypad<'a>,
    flashlight: Flashlight<'a>,
    cal: Calibration<'a>,
    pub settings: Settings,
    pub chip_id: u16,
    pub cal_ok: bool,

    pub screen: Screen,
    pub menu_idx: u8,
    pub list_idx: u8,
    pub edit_val: u8,
    pub torch: bool,
    pub entry: [u8; 6],
    pub entry_len: u8,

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
    pub fn new(
        radio: Radio<'a>,
        keypad: Keypad<'a>,
        flashlight: Flashlight<'a>,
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
            cal,
            settings: s,
            chip_id,
            cal_ok,
            screen: Screen::Home,
            menu_idx: 0,
            list_idx: 0,
            edit_val: 0,
            torch: false,
            entry: [0; 6],
            entry_len: 0,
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
        self.radio.set_tx_allowed(FreqRanges::from_slice(&TX_BANDS));
        self.radio.set_beeps_enabled(self.settings.beep);
        self.radio.set_sql_level(syst, self.settings.squelch);
        self.apply_vfo(syst);
        for _ in 0..4 {
            self.sample_battery();
        }
        self.last_activity_ms = now_ms();
    }

    fn apply_vfo(&mut self, syst: &mut SYST) {
        let f = self.settings.freq();
        self.radio.set_frequency(f);
        self.radio.set_tx_frequency(f);
        self.radio.set_power(self.settings.power);
        self.radio.set_wide_bandwidth(self.settings.wide);
        self.radio.enter_rx(syst);
        self.audio_open = false;
    }

    fn retune(&mut self, syst: &mut SYST) {
        self.radio.set_tx_frequency(self.settings.freq());
        self.radio.retune_rx(syst, self.settings.freq(), self.settings.wide);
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

    pub fn backlight_on(&self) -> bool {
        let t = self.settings.backlight_s as u32;
        t == 0
            || self.transmitting
            || self.audio_open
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
            Setting::Power => power_idx(s.power),
            Setting::Bandwidth => s.wide as u8,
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
                s.power = power_of(v);
                self.radio.set_power(s.power);
            }
            Setting::Bandwidth => {
                s.wide = v == 1;
                self.radio.set_wide_bandwidth(s.wide);
                self.retune(syst);
            }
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
        self.mark_dirty();
    }

    // ---- periodic work ----

    pub fn poll_radio(&mut self, syst: &mut SYST) {
        if self.transmitting {
            return;
        }
        self.audio_open = self.radio.poll_squelch(syst, 2);
        self.rssi_div = self.rssi_div.wrapping_add(1);
        if self.rssi_div % 3 == 0 {
            self.rssi_raw = self.radio.rssi(syst) as u8;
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
        match self.radio.poll_ptt() {
            Some(true) => {
                self.last_activity_ms = now_ms();
                self.start_tx(syst);
            }
            Some(false) => {
                self.tot_latched = false;
                if self.transmitting {
                    self.radio.end_tx(syst);
                    self.transmitting = false;
                    self.audio_open = false;
                }
            }
            None => {}
        }
    }

    fn start_tx(&mut self, syst: &mut SYST) {
        if self.transmitting || self.tot_latched {
            return;
        }
        if self.screen == Screen::Entry {
            self.screen = Screen::Home;
            self.entry_len = 0;
        }
        let f = self.settings.freq();
        if !TX_BANDS.iter().any(|r| r.contains(f)) {
            self.flash_msg("TX: OUT OF BAND");
            return;
        }
        if !self.cal_ok {
            self.flash_msg("TX: NO CALIBRATION");
            return;
        }
        self.radio.set_frequency(f);
        self.radio.set_tx_frequency(f);
        self.radio.set_power(self.settings.power);
        if !self.radio.apply_pa_calibration(&mut self.cal, f, self.settings.power) {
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
        if self.settings.beep {
            self.radio.play_beep(syst);
        }
    }

    fn step_freq(&mut self, syst: &mut SYST, up: bool) {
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

    fn apply_entry(&mut self, syst: &mut SYST) {
        let mut khz: u32 = 0;
        for i in 0..6 {
            let d = if (i as u8) < self.entry_len { self.entry[i] as u32 } else { 0 };
            khz = khz * 10 + d;
        }
        let hz = khz * 1000;
        self.entry_len = 0;
        self.screen = Screen::Home;
        if rx_allowed(hz) {
            self.settings.set_freq(hz);
            self.retune(syst);
            self.mark_dirty();
        } else {
            self.flash_msg("OUT OF RANGE");
        }
    }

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
        if ev.kind != Single && !nav && ev.kind != Long {
            return;
        }
        if ev.kind == Single || (nav && ev.kind == Press) {
            self.beep(syst);
        }
        let up = ev.key == KeyId::Up;

        match self.screen {
            Screen::Home => self.key_home(syst, ev.key, ev.kind, nav, up, digit),
            Screen::Entry => {
                if nav || ev.kind == Long {
                    return;
                }
                if let Some(d) = digit {
                    if (self.entry_len as usize) < self.entry.len() {
                        self.entry[self.entry_len as usize] = d;
                        self.entry_len += 1;
                    }
                    if self.entry_len as usize == self.entry.len() {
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
                if ev.kind != Single {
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
                match ev.key {
                    KeyId::Menu => self.open_menu(syst, self.menu_idx),
                    KeyId::Pound => self.menu_idx = ((self.menu_idx / pg + 1) * pg) % (((n + pg - 1) / pg) * pg),
                    KeyId::Asterisk => {
                        let pages = (n + pg - 1) / pg;
                        self.menu_idx = ((self.menu_idx / pg + pages - 1) % pages) * pg;
                    }
                    KeyId::Exit => self.screen = Screen::Home,
                    _ => {}
                }
                if self.menu_idx >= n {
                    self.menu_idx = n - 1;
                }
            }
            Screen::List(k) => {
                let n = self.list_len(k);
                if nav {
                    if k != ListKind::Info && n > 0 {
                        self.list_idx = if up { (self.list_idx + n - 1) % n } else { (self.list_idx + 1) % n };
                    }
                    return;
                }
                if ev.kind != Single {
                    return;
                }
                match ev.key {
                    KeyId::Menu => match k {
                        ListKind::Radio | ListKind::Display => {
                            let it = settings_of(k)[self.list_idx as usize];
                            self.edit_val = self.setting_value(it);
                            self.screen = Screen::Edit(k);
                        }
                        ListKind::Weather => {
                            self.settings.set_freq(WX_FREQS[self.list_idx as usize]);
                            self.retune(syst);
                            self.mark_dirty();
                            self.screen = Screen::Home;
                        }
                        ListKind::Info => {}
                    },
                    KeyId::Exit => self.screen = Screen::Menu,
                    _ => {}
                }
            }
            Screen::Edit(k) => {
                let it = settings_of(k)[self.list_idx as usize];
                let n = it.choices().max(1);
                if nav {
                    self.edit_val = if up { (self.edit_val + 1) % n } else { (self.edit_val + n - 1) % n };
                    return;
                }
                match ev.key {
                    KeyId::Menu if ev.kind == Single => {
                        self.set_setting(syst, it, self.edit_val);
                        self.screen = Screen::List(k);
                    }
                    KeyId::Exit => self.screen = Screen::List(k),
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
                let v = (power_idx(self.settings.power) + 1) % 3;
                self.set_setting(syst, Setting::Power, v);
            }
            KeyId::Ab => {
                self.settings.active ^= 1;
                self.retune(syst);
                self.mark_dirty();
            }
            KeyId::Band => {
                let f = self.settings.freq();
                let i = BAND_PRESETS.iter().position(|&b| b > f).unwrap_or(0);
                self.settings.set_freq(BAND_PRESETS[i]);
                self.retune(syst);
                self.mark_dirty();
            }
            KeyId::Asterisk => self.flash_msg("SCAN: NOT YET"),
            KeyId::Vm => self.flash_msg("CHANNELS: NOT YET"),
            KeyId::Side1 => {
                self.monitor = !self.monitor;
                self.radio.set_monitor(self.monitor);
            }
            KeyId::Side2 => self.toggle_torch(),
            KeyId::Exit => self.msg = None,
            _ => {}
        }
    }

    fn toggle_torch(&mut self) {
        self.flashlight.toggle();
        self.torch = !self.torch;
    }

    fn list_len(&self, k: ListKind) -> u8 {
        match k {
            ListKind::Radio | ListKind::Display => settings_of(k).len() as u8,
            ListKind::Weather => WX_FREQS.len() as u8,
            ListKind::Info => INFO_ROWS,
        }
    }

    fn open_menu(&mut self, _syst: &mut SYST, i: u8) {
        self.list_idx = 0;
        match i {
            item::RADIO => self.screen = Screen::List(ListKind::Radio),
            item::DISPLAY => self.screen = Screen::List(ListKind::Display),
            item::WEATHER => {
                let f = self.settings.freq();
                self.list_idx = WX_FREQS.iter().position(|&w| w == f).unwrap_or(0) as u8;
                self.screen = Screen::List(ListKind::Weather);
            }
            item::INFO => self.screen = Screen::List(ListKind::Info),
            item::TORCH => {
                self.toggle_torch();
                self.flash_msg(if self.torch { "TORCH ON" } else { "TORCH OFF" });
            }
            item::CHANNEL => self.flash_msg("CHANNELS: NOT YET"),
            item::SCAN => self.flash_msg("SCAN: NOT YET"),
            item::FM => self.flash_msg("FM RADIO: NOT YET"),
            item::COPY => self.flash_msg("FREQ COPY: NOT YET"),
            item::DTMF => self.flash_msg("DTMF: NOT YET"),
            item::TIMER => self.flash_msg("TIMER: NOT YET"),
            item::DEV => self.flash_msg("DEV TOOLS: NOT YET"),
            item::SPECTRUM => self.flash_msg("SPECTRUM: NOT YET"),
            _ => {}
        }
    }
}
