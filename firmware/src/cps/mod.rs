//! PC link while the firmware runs. MVP is read-only: handshake, raw NOR
//! read (backups via tools/dump_nor.py) and END. No write commands.

pub mod frame;

use cortex_m::peripheral::syst::SystClkSource;
use cortex_m::peripheral::{SCB, SYST};

use crate::hal;

const HANDSHAKE: &[u8] = b"PROGRAMBF-5RH";
const ACK: u8 = 0x06;
const IDLE_TIMEOUT_MS: u32 = 2000;
const FLASH_CHIP_SIZE: u32 = 0x20_0000;
const FLASH_RAW_CHUNK: u32 = 64;

pub struct HandshakeDetector {
    matched: usize,
}

impl HandshakeDetector {
    pub const fn new() -> Self {
        HandshakeDetector { matched: 0 }
    }

    pub fn poll(&mut self) -> bool {
        while let Some(byte) = hal::uart::take_byte() {
            if byte == HANDSHAKE[self.matched] {
                self.matched += 1;
                if self.matched == HANDSHAKE.len() {
                    self.matched = 0;
                    return true;
                }
            } else {
                self.matched = usize::from(byte == HANDSHAKE[0]);
            }
        }
        false
    }
}

/// Runs until END (or 2 s of silence), then resets the MCU.
/// `read_nor` fills a buffer from the external flash.
pub fn run_session(syst: &mut SYST, mut read_nor: impl FnMut(u32, &mut [u8])) -> ! {
    hal::uart::write_byte(ACK);

    syst.set_clock_source(SystClkSource::Core);
    syst.set_reload(hal::clock::SCLK_HZ / 1000 - 1);
    syst.clear_current();
    syst.enable_counter();

    let mut reader = frame::FrameReader::new();
    let mut idle_ms: u32 = 0;
    loop {
        if syst.has_wrapped() {
            idle_ms += 1;
            if idle_ms >= IDLE_TIMEOUT_MS {
                SCB::sys_reset();
            }
        }
        let Some(byte) = hal::uart::take_byte() else {
            continue;
        };
        idle_ms = 0;
        let f = match reader.feed(byte) {
            frame::FeedResult::Pending => continue,
            frame::FeedResult::CrcError { addr } => {
                send_error(addr, frame::ERR_BAD_CRC);
                continue;
            }
            frame::FeedResult::Frame(f) => f,
        };
        match f.cmd {
            frame::CMD_READ_FLASH_RAW => {
                let addr = f.addr as u32 * FLASH_RAW_CHUNK;
                if addr + FLASH_RAW_CHUNK > FLASH_CHIP_SIZE {
                    send_error(f.addr, frame::ERR_BAD_ADDR);
                    continue;
                }
                let mut buf = [0u8; FLASH_RAW_CHUNK as usize];
                read_nor(addr, &mut buf);
                send_response(frame::CMD_READ_FLASH_RAW, f.addr, &buf);
            }
            frame::CMD_END => {
                send_response(frame::CMD_END, f.addr, &[]);
                hal::uart::flush();
                SCB::sys_reset();
            }
            _ => send_error(f.addr, frame::ERR_BAD_LEN),
        }
    }
}

fn send_response(cmd: u8, addr: u16, data: &[u8]) {
    let mut out = [0u8; 8 + frame::MAX_DATA];
    let n = frame::encode(&mut out, cmd, addr, data);
    hal::uart::write_bytes(&out[..n]);
}

fn send_error(addr: u16, code: u8) {
    send_response(frame::CMD_ERROR, addr, &[code]);
}
