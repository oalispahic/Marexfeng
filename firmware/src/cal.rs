//! Read-only access to the radio's factory calibration in the SPI NOR
//! (0xF000..0xFFFF). Addresses and table layout follow the stock firmware
//! (via the bf-5rh port). Nothing in this module can write.

use crate::device::radio::Power;
use crate::drivers::fd6818b::SquelchCal;
use crate::drivers::norflash::{NorFlash, CAL_BLOCK_ADDR, CAL_BLOCK_LEN};

const PA_TABLE_BASE_HIGH: u32 = 0xF000;
const PA_TABLE_BASE_MID: u32 = 0xF040;
const PA_TABLE_BASE_LOW: u32 = 0xF080;
const TH_SQL_TAB_ADDR: u32 = 0xF0C0;
const TH_SQL_TAB_MUTE_ADDR: u32 = 0xF0D0;
const OFFSET_SQL_U_400_ADDR: u32 = 0xF0E0;
const OFFSET_SQL_V_136_ADDR: u32 = 0xF0F0;
const OFFSET_SQL_V_200_ADDR: u32 = 0xF100;
const OFFSET_SQL_U_350_ADDR: u32 = 0xF110;
const DEV_BATT_ADDR: u32 = 0xF200;
pub const DEV_BATT_LEN: usize = 6;

pub struct Calibration<'a> {
    pub(crate) nor: NorFlash<'a>,
}

impl<'a> Calibration<'a> {
    pub fn new(nor: NorFlash<'a>) -> Self {
        Calibration { nor }
    }

    /// `true` if the PA table looks programmed (first byte not erased).
    pub fn present(&mut self) -> bool {
        let mut b = [0u8; 1];
        self.nor.read_bytes(PA_TABLE_BASE_HIGH, &mut b);
        b[0] != 0xFF
    }

    /// 11-byte block at 0xF210: [0..5] audio cal, [6] xtal adjust.
    pub fn block(&mut self) -> [u8; CAL_BLOCK_LEN] {
        let mut buf = [0u8; CAL_BLOCK_LEN];
        self.nor.read_bytes(CAL_BLOCK_ADDR, &mut buf);
        buf
    }

    pub fn squelch(&mut self) -> SquelchCal {
        let mut cal = SquelchCal::DEFAULT;
        self.nor.read_bytes(TH_SQL_TAB_ADDR, &mut cal.th_in);
        self.nor.read_bytes(TH_SQL_TAB_MUTE_ADDR, &mut cal.th_out);
        self.nor.read_bytes(OFFSET_SQL_U_400_ADDR, &mut cal.off_u400);
        self.nor.read_bytes(OFFSET_SQL_U_350_ADDR, &mut cal.off_u350);
        self.nor.read_bytes(OFFSET_SQL_V_136_ADDR, &mut cal.off_v136);
        self.nor.read_bytes(OFFSET_SQL_V_200_ADDR, &mut cal.off_v200);
        cal
    }

    fn pa_addr(freq_hz: u32, power: Power) -> Option<u32> {
        let base = match power {
            Power::High => PA_TABLE_BASE_HIGH,
            Power::Mid => PA_TABLE_BASE_MID,
            Power::Low => PA_TABLE_BASE_LOW,
        };
        let mhz = freq_hz / 1_000_000;
        if freq_hz >= 400_000_000 {
            Some(base + (mhz - 400) / 10)
        } else if freq_hz >= 200_000_000 {
            Some(base + 0x20 + (mhz - 200) / 5)
        } else if freq_hz >= 130_000_000 {
            Some(base + 0x10 + ((mhz - 130) / 3).min(15))
        } else {
            None
        }
    }

    /// Calibrated APC target for this TX frequency/power, `None` if the
    /// band has no table entry (caller must then refuse to transmit).
    pub fn read_pa_calibration(&mut self, freq_hz: u32, power: Power) -> Option<u8> {
        let addr = Self::pa_addr(freq_hz, power)?;
        let mut b = [0u8; 1];
        self.nor.read_bytes(addr, &mut b);
        (b[0] != 0xFF && b[0] != 0x00).then_some(b[0])
    }

    /// Battery thresholds (ADC raw >> 4) for 0..4 bars.
    pub fn battery(&mut self) -> [u8; DEV_BATT_LEN] {
        let mut buf = [0u8; DEV_BATT_LEN];
        self.nor.read_bytes(DEV_BATT_ADDR, &mut buf);
        if buf[0] == 0x00 || buf[0] == 0xFF {
            buf = [130, 139, 156, 165, 183, 0];
        }
        buf
    }

    pub fn read_raw(&mut self, addr: u32, buf: &mut [u8]) {
        self.nor.read_bytes(addr, buf);
    }
}
