//! Marex settings record: one wear-leveled, CRC-checked slot in its own
//! NOR sector. A missing/foreign record just yields defaults.

use crate::device::radio::Power;
use crate::drivers::norflash::NorFlash;
use crate::hal::wear_leveled::WearLeveledRegion;

/// Same sector the bf-5rh base used for its settings; its old record (or
/// the stock one) fails our magic/CRC check and is replaced on first save.
const SETTINGS_ADDR: u32 = 0x9000;
const LEN: usize = 32;
const MAGIC: [u8; 4] = *b"MRX1";
const REGION: WearLeveledRegion<LEN> = WearLeveledRegion::new(SETTINGS_ADDR, 16);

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
    pub freq_hz: u32,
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
}

impl Settings {
    pub const DEFAULT: Settings = Settings {
        freq_hz: 145_500_000,
        step_idx: 3,
        squelch: 3,
        power: Power::Low,
        wide: false,
        status_info: StatusInfo::Voltage,
        rx_display: RxDisplay::RssiBar,
        backlight_s: 15,
        beep: true,
        battery_cal_raw: 2537,
    };

    pub fn step_hz(&self) -> u32 {
        STEPS_HZ[(self.step_idx as usize).min(STEPS_HZ.len() - 1)]
    }

    fn to_bytes(self) -> [u8; LEN] {
        let mut b = [0xFFu8; LEN];
        b[0..4].copy_from_slice(&MAGIC);
        b[4..8].copy_from_slice(&self.freq_hz.to_le_bytes());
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
        b
    }

    fn from_bytes(b: &[u8; LEN]) -> Option<Settings> {
        if b[0..4] != MAGIC {
            return None;
        }
        let d = Settings::DEFAULT;
        let cal = u16::from_le_bytes([b[16], b[17]]);
        Some(Settings {
            freq_hz: u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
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
