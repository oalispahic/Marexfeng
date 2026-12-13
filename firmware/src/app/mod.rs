//! Marex MVP application state machine: single VFO, frequency entry,
//! scrollable menu, NOAA weather presets, TX guarded by band + calibration.

use cortex_m::peripheral::SYST;

use crate::cal::Calibration;
use crate::device::flashlight::Flashlight;
use crate::device::keypad::{KeyEvent, KeyEventKind, KeyId, Keypad};
use crate::device::radio::{FreqRange, FreqRanges, Power, Radio};
use crate::hal::uptime;
use crate::settings::{RxDisplay, Settings, StatusInfo, STEPS_HZ};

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

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Home,
    Entry,
    Menu,
    Edit,
    Weather,
    About,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    Squelch,
    Step,
    Power,
    Bandwidth,
    StatusInfo,
    RxDisplay,
    Backlight,
    KeyBeep,
    Weather,
    Spectrum,
    About,
}

pub const MENU: [MenuItem; 11] = [
    MenuItem::Squelch,
    MenuItem::Step,
    MenuItem::Power,
    MenuItem::Bandwidth,
    MenuItem::StatusInfo,
    MenuItem::RxDisplay,
    MenuItem::Backlight,
    MenuItem::KeyBeep,
    MenuItem::Weather,
    MenuItem::Spectrum,
    MenuItem::About,
];

impl MenuItem {
    pub fn label(self) -> &'static str {
        match self {
            MenuItem::Squelch => "Squelch",
            MenuItem::Step => "Step",
            MenuItem::Power => "TX power",
            MenuItem::Bandwidth => "Bandwidth",
            MenuItem::StatusInfo => "Status bar",
            MenuItem::RxDisplay => "RX display",
            MenuItem::Backlight => "Backlight",
            MenuItem::KeyBeep => "Key beep",
            MenuItem::Weather => "Weather (NOAA)",
            MenuItem::Spectrum => "Spectrum",
            MenuItem::About => "About",
        }
    }

    /// Number of selectable values, 0 for items that open a screen.
    pub fn choices(self) -> u8 {
        match self {
            MenuItem::Squelch => 10,
            MenuItem::Step => STEPS_HZ.len() as u8,
            MenuItem::Power => 3,
            MenuItem::Bandwidth | MenuItem::StatusInfo | MenuItem::RxDisplay | MenuItem::KeyBeep => 2,
            MenuItem::Backlight => BACKLIGHT_CHOICES.len() as u8,
            _ => 0,
        }
    }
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
    pub edit_val: u8,
    pub wx_idx: u8,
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
        if !rx_allowed(s.freq_hz) {
            s.freq_hz = Settings::DEFAULT.freq_hz;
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
            edit_val: 0,
            wx_idx: 0,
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
        let f = self.settings.freq_hz;
        self.radio.set_frequency(f);
        self.radio.set_tx_frequency(f);
        self.radio.set_power(self.settings.power);
        self.radio.set_wide_bandwidth(self.settings.wide);
        self.radio.enter_rx(syst);
        self.audio_open = false;
    }

    fn retune(&mut self, syst: &mut SYST) {
        self.radio.set_tx_frequency(self.settings.freq_hz);
        self.radio.retune_rx(syst, self.settings.freq_hz, self.settings.wide);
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
        self.screen == Screen::Home
            && self.settings.rx_display == RxDisplay::FullScreen
            && self.audio_open
            && !self.transmitting
    }

    pub fn edit_label(&self, item: MenuItem, v: u8) -> &'static str {
        match item {
            MenuItem::Power => ["Low", "Mid", "High"][v as usize % 3],
            MenuItem::Bandwidth => ["Narrow", "Wide"][v as usize % 2],
            MenuItem::StatusInfo => ["Voltage", "Uptime"][v as usize % 2],
            MenuItem::RxDisplay => ["RSSI bar", "Full screen"][v as usize % 2],
            MenuItem::KeyBeep => ["Off", "On"][v as usize % 2],
            MenuItem::Step => ["5k", "6.25k", "10k", "12.5k", "25k", "100k"][v as usize % 6],
            _ => "",
        }
    }

    /// Current stored value of a menu item, as a choice index.
    pub fn item_value(&self, item: MenuItem) -> u8 {
        let s = &self.settings;
        match item {
            MenuItem::Squelch => s.squelch,
            MenuItem::Step => s.step_idx,
            MenuItem::Power => power_idx(s.power),
            MenuItem::Bandwidth => s.wide as u8,
            MenuItem::StatusInfo => (s.status_info == StatusInfo::Uptime) as u8,
            MenuItem::RxDisplay => (s.rx_display == RxDisplay::FullScreen) as u8,
            MenuItem::Backlight => BACKLIGHT_CHOICES
                .iter()
                .position(|&b| b == s.backlight_s)
                .unwrap_or(3) as u8,
            MenuItem::KeyBeep => s.beep as u8,
            _ => 0,
        }
    }

    fn set_item_value(&mut self, syst: &mut SYST, item: MenuItem, v: u8) {
        let s = &mut self.settings;
        match item {
            MenuItem::Squelch => {
                s.squelch = v.min(9);
                self.radio.set_sql_level(syst, s.squelch);
            }
            MenuItem::Step => s.step_idx = v,
            MenuItem::Power => {
                s.power = power_of(v);
                self.radio.set_power(s.power);
            }
            MenuItem::Bandwidth => {
                s.wide = v == 1;
                self.radio.set_wide_bandwidth(s.wide);
                self.retune(syst);
            }
            MenuItem::StatusInfo => {
                s.status_info = if v == 1 { StatusInfo::Uptime } else { StatusInfo::Voltage }
            }
            MenuItem::RxDisplay => {
                s.rx_display = if v == 1 { RxDisplay::FullScreen } else { RxDisplay::RssiBar }
            }
            MenuItem::Backlight => s.backlight_s = BACKLIGHT_CHOICES[v as usize % BACKLIGHT_CHOICES.len()],
            MenuItem::KeyBeep => {
                s.beep = v == 1;
                self.radio.set_beeps_enabled(s.beep);
            }
            _ => return,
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
            self.flash_msg("TX timeout");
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
        let f = self.settings.freq_hz;
        if !TX_BANDS.iter().any(|r| r.contains(f)) {
            self.flash_msg("TX: out of band");
            return;
        }
        if !self.cal_ok {
            self.flash_msg("TX: no calibration");
            return;
        }
        self.radio.set_frequency(f);
        self.radio.set_tx_frequency(f);
        self.radio.set_power(self.settings.power);
        if !self.radio.apply_pa_calibration(&mut self.cal, f, self.settings.power) {
            self.flash_msg("TX: no PA cal");
            return;
        }
        if self.radio.enter_tx(syst) {
            self.transmitting = true;
            self.tx_start_ms = now_ms();
        } else {
            self.flash_msg("TX refused");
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
        let f = self.settings.freq_hz;
        let snapped = f - f % step;
        let next = if up {
            snapped + step
        } else if snapped == f {
            f.saturating_sub(step)
        } else {
            snapped
        };
        if rx_allowed(next) {
            self.settings.freq_hz = next;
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
            self.settings.freq_hz = hz;
            self.retune(syst);
            self.mark_dirty();
        } else {
            self.flash_msg("Out of range");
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
                self.flash_msg("Unlocked");
            } else if ev.kind == Single {
                self.flash_msg("Locked: hold #");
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
            Screen::Home => {
                if nav {
                    self.step_freq(syst, up);
                    return;
                }
                if ev.kind == Long {
                    if ev.key == KeyId::Pound {
                        self.locked = true;
                        self.flash_msg("Keypad locked");
                    }
                    return;
                }
                if let Some(d) = digit {
                    self.entry[0] = d;
                    self.entry_len = 1;
                    self.screen = Screen::Entry;
                    return;
                }
                match ev.key {
                    KeyId::Menu => self.screen = Screen::Menu,
                    KeyId::Asterisk => {
                        let v = (power_idx(self.settings.power) + 1) % 3;
                        self.set_item_value(syst, MenuItem::Power, v);
                    }
                    KeyId::Ab => {
                        let v = !self.settings.wide as u8;
                        self.set_item_value(syst, MenuItem::Bandwidth, v);
                    }
                    KeyId::Side1 => {
                        self.monitor = !self.monitor;
                        self.radio.set_monitor(self.monitor);
                    }
                    KeyId::Side2 => self.flashlight.toggle(),
                    KeyId::Exit => self.msg = None,
                    _ => {}
                }
            }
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
                let n = MENU.len() as u8;
                if nav {
                    self.menu_idx = if up { (self.menu_idx + n - 1) % n } else { (self.menu_idx + 1) % n };
                    return;
                }
                match ev.key {
                    KeyId::Menu if ev.kind == Single => {
                        let item = MENU[self.menu_idx as usize];
                        match item {
                            MenuItem::Weather => self.screen = Screen::Weather,
                            MenuItem::About => self.screen = Screen::About,
                            MenuItem::Spectrum => self.flash_msg("Spectrum: coming soon"),
                            _ => {
                                self.edit_val = self.item_value(item);
                                self.screen = Screen::Edit;
                            }
                        }
                    }
                    KeyId::Exit => self.screen = Screen::Home,
                    _ => {}
                }
            }
            Screen::Edit => {
                let item = MENU[self.menu_idx as usize];
                let n = item.choices().max(1);
                if nav {
                    self.edit_val = if up { (self.edit_val + 1) % n } else { (self.edit_val + n - 1) % n };
                    return;
                }
                match ev.key {
                    KeyId::Menu if ev.kind == Single => {
                        self.set_item_value(syst, item, self.edit_val);
                        self.screen = Screen::Menu;
                    }
                    KeyId::Exit => self.screen = Screen::Menu,
                    _ => {}
                }
            }
            Screen::Weather => {
                let n = WX_FREQS.len() as u8;
                if nav {
                    self.wx_idx = if up { (self.wx_idx + n - 1) % n } else { (self.wx_idx + 1) % n };
                    return;
                }
                match ev.key {
                    KeyId::Menu if ev.kind == Single => {
                        self.settings.freq_hz = WX_FREQS[self.wx_idx as usize];
                        self.retune(syst);
                        self.mark_dirty();
                        self.screen = Screen::Home;
                    }
                    KeyId::Exit => self.screen = Screen::Menu,
                    _ => {}
                }
            }
            Screen::About => {
                if ev.key == KeyId::Exit || ev.key == KeyId::Menu {
                    self.screen = Screen::Menu;
                }
            }
        }
    }
}
