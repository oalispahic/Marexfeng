//! Marex settings record: one wear-leveled, CRC-checked slot in its own
//! NOR sector. A missing/foreign record just yields defaults.

use crate::device::radio::Power;
use crate::drivers::norflash::NorFlash;
use crate::hal::wear_leveled::WearLeveledRegion;

/// Same sector the bf-5rh base used for its settings; its old record (or
/// the stock one) fails our magic/CRC check and is replaced on first save.
const SETTINGS_ADDR: u32 = 0x9000;
const LEN: usize = 48;
const MAGIC: [u8; 4] = *b"MRX2";
const REGION: WearLeveledRegion<LEN> = WearLeveledRegion::new(SETTINGS_ADDR, 16);

/// Repeater offsets (kHz) for the VFO shift setting.
pub const OFFSETS_KHZ: [u32; 5] = [0, 600, 1600, 5000, 7600];

pub const STEPS_HZ: [u32; 6] = [5_000, 6_250, 10_000, 12_500, 25_000, 100_000];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StatusInfo {
    Voltage,
    Uptime,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RxDisplay {
    RssiBar,
    FullScreen,
}

#[derive(Clone, Copy)]
pub struct Settings {
    /// VFO A and B frequencies.
    pub vfo: [u32; 2],
    /// Active VFO (0 = A, 1 = B).
    pub active: u8,
    /// Colour theme index (ui::theme::THEMES).
    pub theme: u8,
    /// Channel (MR) mode per VFO, and the channel slot each side shows.
    pub mr: [bool; 2],
    pub slot: [u16; 2],
    /// VFO-mode tones (channels::tone_code index), shift 0 off/1 +/2 -, offset index.
    pub rx_tone: u8,
    pub tx_tone: u8,
    pub shift: u8,
    pub offset_idx: u8,
    /// FM broadcast, 0.1 MHz units, and four presets.
    pub fm: u16,
    pub fm_presets: [u16; 4],
    pub step_idx: u8,
    pub squelch: u8,
    pub power: Power,
    pub wide: bool,
    pub status_info: StatusInfo,
    pub rx_display: RxDisplay,
    /// Backlight timeout in seconds, 0 = always on.
    pub backlight_s: u8,
    pub beep: bool,
    /// ADC raw reading that corresponds to 7.60 V.
    pub battery_cal_raw: u16,
    /// TX band lock (device::radio::BandLock::from_u8), 0 = CE HAM.
    pub tx_lock: u8,
}

impl Settings {
    pub const DEFAULT: Settings = Settings {
        vfo: [145_500_000, 433_500_000],
        active: 0,
        theme: 0,
        mr: [false; 2],
        slot: [1, 1],
        rx_tone: 0,
        tx_tone: 0,
        shift: 0,
        offset_idx: 1,
        fm: 985,
        fm_presets: [889, 924, 985, 1042],
        step_idx: 3,
        squelch: 3,
        power: Power::Low,
        wide: false,
        status_info: StatusInfo::Voltage,
        rx_display: RxDisplay::RssiBar,
        backlight_s: 15,
        beep: true,
        battery_cal_raw: 2537,
        tx_lock: 0,
    };

    pub fn freq(&self) -> u32 {
        self.vfo[(self.active & 1) as usize]
    }

    pub fn set_freq(&mut self, hz: u32) {
        self.vfo[(self.active & 1) as usize] = hz;
    }

    pub fn step_hz(&self) -> u32 {
        STEPS_HZ[(self.step_idx as usize).min(STEPS_HZ.len() - 1)]
    }

    fn to_bytes(self) -> [u8; LEN] {
        let mut b = [0xFFu8; LEN];
        b[0..4].copy_from_slice(&MAGIC);
        b[4..8].copy_from_slice(&self.vfo[0].to_le_bytes());
        b[8] = self.step_idx;
        b[9] = self.squelch;
        b[10] = match self.power {
            Power::Low => 0,
            Power::Mid => 1,
            Power::High => 2,
        };
        b[11] = self.wide as u8;
        b[12] = (self.status_info == StatusInfo::Uptime) as u8;
        b[13] = (self.rx_display == RxDisplay::FullScreen) as u8;
        b[14] = self.backlight_s;
        b[15] = self.beep as u8;
        b[16..18].copy_from_slice(&self.battery_cal_raw.to_le_bytes());
        b[18..22].copy_from_slice(&self.vfo[1].to_le_bytes());
        b[22] = self.active;
        b[23] = self.theme;
        b[24] = self.mr[0] as u8 | (self.mr[1] as u8) << 1;
        b[25..27].copy_from_slice(&self.slot[0].to_le_bytes());
        b[27..29].copy_from_slice(&self.slot[1].to_le_bytes());
        b[29..31].copy_from_slice(&self.fm.to_le_bytes());
        b[31] = self.rx_tone;
        b[32] = self.tx_tone;
        b[33] = self.shift;
        b[34] = self.offset_idx;
        for i in 0..4 {
            b[35 + 2 * i..37 + 2 * i].copy_from_slice(&self.fm_presets[i].to_le_bytes());
        }
        b[43] = self.tx_lock;
        b
    }

    fn from_bytes(b: &[u8; LEN]) -> Option<Settings> {
        if b[0..4] != MAGIC {
            return None;
        }
        let d = Settings::DEFAULT;
        let cal = u16::from_le_bytes([b[16], b[17]]);
        
        let fb = u32::from_le_bytes([b[18], b[19], b[20], b[21]]);
        Some(Settings {
            vfo: [
                u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
                if fb == u32::MAX { d.vfo[1] } else { fb },
            ],
            active: if b[22] == 1 { 1 } else { 0 },
            theme: if (b[23] as usize) < crate::ui::theme::THEMES.len() { b[23] } else { 0 },
            mr: [b[24] & 1 != 0, b[24] & 2 != 0],
            slot: [
                u16::from_le_bytes([b[25], b[26]]).min(999),
                u16::from_le_bytes([b[27], b[28]]).min(999),
            ],
            fm: {
                let f = u16::from_le_bytes([b[29], b[30]]);
                if (650..=1080).contains(&f) { f } else { d.fm }
            },
            rx_tone: if b[31] < crate::channels::TONE_CHOICES { b[31] } else { 0 },
            tx_tone: if b[32] < crate::channels::TONE_CHOICES { b[32] } else { 0 },
            shift: b[33].min(2),
            offset_idx: if (b[34] as usize) < OFFSETS_KHZ.len() { b[34] } else { d.offset_idx },
            fm_presets: {
                let mut p = d.fm_presets;
                for i in 0..4 {
                    let f = u16::from_le_bytes([b[35 + 2 * i], b[36 + 2 * i]]);
                    if (650..=1080).contains(&f) {
                        p[i] = f;
                    }
                }
                p
            },
            step_idx: if (b[8] as usize) < STEPS_HZ.len() { b[8] } else { d.step_idx },
            squelch: b[9].min(9),
            power: match b[10] {
                1 => Power::Mid,
                2 => Power::High,
                _ => Power::Low,
            },
            wide: b[11] == 1,
            status_info: if b[12] == 1 { StatusInfo::Uptime } else { StatusInfo::Voltage },
            rx_display: if b[13] == 1 { RxDisplay::FullScreen } else { RxDisplay::RssiBar },
            backlight_s: b[14],
            beep: b[15] != 0,
            tx_lock: if b[43] < 10 { b[43] } else { 0 },
            battery_cal_raw: if cal == 0 || cal == 0xFFFF { d.battery_cal_raw } else { cal },
        })
    }

    pub fn load(nor: &mut NorFlash) -> Settings {
        REGION
            .load(nor)
            .and_then(|b| Settings::from_bytes(&b))
            .unwrap_or(Settings::DEFAULT)
    }

    pub fn save(&self, nor: &mut NorFlash) {
        REGION.save(nor, &self.to_bytes());
    }
}
