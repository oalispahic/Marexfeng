//! DEV TOOLS: NOR viewer, UART dump / monitor / baud, RF register viewer,
//! key tester, battery ADC, settings reset, reboot. All read-only except
//! "Reset settings", which erases only the Marex settings sector (0x9000).

use cortex_m::peripheral::SYST;

use super::{App, ListKind, Screen};
use crate::device::keypad::KeyId;
use crate::fmt::Buf;
use crate::ui::Row;

/// USART1 runs from a 120 MHz clock (115200 = 1042).
const UART_CLK: u32 = 120_000_000;
pub const BAUDS: [u32; 7] = [9_600, 19_200, 38_400, 57_600, 115_200, 230_400, 460_800];
const BAUD_DEFAULT: u8 = 4;
/// (name, address, length) of the UART dump targets.
pub const AREAS: [(&str, u32, u32); 5] = [
    ("CAL 4K", 0xF000, 0x1000),
    ("SETTINGS", 0x9000, 0x1000),
    ("CHANNELS", 0x0000, 0x8000),
    ("VFO+DTMF", 0x8000, 0x3000),
    ("FULL 2MB", 0x0, 0x20_0000),
];
pub const DEV_ROWS: u16 = 10;
const CHUNK: usize = 128;
const KEY_NAMES: [&str; 21] = [
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "*", "#", "MENU", "EXIT", "UP", "DOWN", "V/M", "A/B",
    "BAND", "SIDE1", "SIDE2",
];
const KIND_NAMES: [&str; 5] = ["PRESS", "RELEASE", "SINGLE", "LONG", "REPEAT"];

pub struct Dev {
    pub baud: u8,
    pub area: u8,
    /// Bytes sent so far; `None` = no dump running.
    pub dump: Option<u32>,
    pub dump_done: bool,
    crc: u16,
    /// Last 28 received bytes, oldest first, and the total count.
    pub rx: [u8; 28],
    pub rx_n: u32,
    pub reg_base: u8,
    pub regs: [u16; 7],
    pub last_key: Option<(u8, u8)>,
    pub reset_armed: bool,
}

impl Dev {
    pub const fn new() -> Self {
        Dev {
            baud: BAUD_DEFAULT,
            area: 0,
            dump: None,
            dump_done: false,
            crc: 0,
            rx: [0; 28],
            rx_n: 0,
            reg_base: 0,
            regs: [0; 7],
            last_key: None,
            reset_armed: false,
        }
    }
}

fn set_baud(b: u32) {
    let regs = unsafe { &*at32f421_pac::Usart1::ptr() };
    crate::hal::uart::flush();
    regs.baudr().write(|w| unsafe { w.div().bits((UART_CLK / b) as u16) });
}

fn crc_update(mut crc: u16, data: &[u8]) -> u16 {
    for &byte in data {
        crc ^= (byte as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

impl App<'_> {
    /// While true, the UART belongs to the dev tools: no CPS handshake
    /// detection and no PTT polling (RX shares the PTT line on the K-cable).
    pub fn uart_busy(&self) -> bool {
        self.dev.dump.is_some() || self.screen == Screen::List(ListKind::Uart)
    }

    pub(super) fn note_key(&mut self, key: KeyId, kind: u8) {
        if kind != 1 {
            self.dev.last_key = Some((key as u8, kind));
        }
    }

    pub(super) fn open_dev(&mut self, idx: u16) {
        self.dev.reset_armed = false;
        self.open_list(ListKind::Dev, idx);
    }

    fn leave_dev(&mut self) {
        self.dev.dump = None;
        if self.dev.baud != BAUD_DEFAULT {
            self.dev.baud = BAUD_DEFAULT;
            set_baud(BAUDS[BAUD_DEFAULT as usize]);
        }
        self.screen = Screen::Menu;
    }

    fn read_regs(&mut self, syst: &mut SYST) {
        for i in 0..7u8 {
            self.dev.regs[i as usize] = self.radio.read_rf_reg(syst, self.dev.reg_base.wrapping_add(i) & 0x7F);
        }
    }

    /// Handles keys on Dev / Uart / Regs. Returns false for keys the generic list code should handle.
    pub(super) fn key_dev(&mut self, syst: &mut SYST, k: ListKind, key: KeyId, nav: bool, up: bool, single: bool) -> bool {
        match k {
            ListKind::Dev => {
                if nav {
                    self.dev.reset_armed = false;
                    return false;
                }
                if !single {
                    return true;
                }
                match key {
                    KeyId::Menu => self.dev_select(syst),
                    KeyId::Exit => self.leave_dev(),
                    _ => {}
                }
            }
            ListKind::Uart => {
                if single {
                    match key {
                        KeyId::Menu => {
                            self.dev.rx = [0; 28];
                            self.dev.rx_n = 0;
                        }
                        KeyId::Exit => self.open_dev(3),
                        _ => {}
                    }
                }
            }
            ListKind::Regs => {
                if nav {
                    self.dev.reg_base = if up { self.dev.reg_base.wrapping_sub(1) } else { self.dev.reg_base.wrapping_add(1) } & 0x7F;
                } else if single {
                    match key {
                        KeyId::Pound => self.dev.reg_base = self.dev.reg_base.wrapping_add(7) & 0x7F,
                        KeyId::Asterisk => self.dev.reg_base = self.dev.reg_base.wrapping_sub(7) & 0x7F,
                        KeyId::Menu => {}
                        KeyId::Exit => {
                            self.open_dev(5);
                            return true;
                        }
                        _ => return true,
                    }
                } else {
                    return true;
                }
                self.read_regs(syst);
            }
            _ => return false,
        }
        true
    }

    fn dev_select(&mut self, syst: &mut SYST) {
        let row = self.list_idx;
        if row != 7 {
            self.dev.reset_armed = false;
        }
        match row {
            0 => self.open_list(ListKind::Nor, 0),
            1 => {
                self.dev.area = (self.dev.area + 1) % AREAS.len() as u8;
                self.dev.dump_done = false;
            }
            2 => {
                if self.dev.dump.is_some() {
                    self.dev.dump = None;
                    self.flash_msg("DUMP STOPPED");
                } else {
                    let (_, addr, len) = AREAS[self.dev.area as usize];
                    let mut h = [0u8; 12];
                    h[0..4].copy_from_slice(b"MRXD");
                    h[4..8].copy_from_slice(&addr.to_le_bytes());
                    h[8..12].copy_from_slice(&len.to_le_bytes());
                    crate::hal::uart::write_bytes(&h);
                    self.dev.crc = 0;
                    self.dev.dump_done = false;
                    self.dev.dump = Some(0);
                }
            }
            3 => {
                while crate::hal::uart::take_byte().is_some() {}
                self.open_list(ListKind::Uart, 0);
            }
            4 => {
                self.dev.baud = (self.dev.baud + 1) % BAUDS.len() as u8;
                set_baud(BAUDS[self.dev.baud as usize]);
            }
            5 => {
                self.open_list(ListKind::Regs, 0);
                self.read_regs(syst);
            }
            7 => {
                if self.dev.reset_armed {
                    self.shutdown(syst);
                    self.cal.nor.erase_sector(0x9000);
                    cortex_m::peripheral::SCB::sys_reset();
                }
                self.dev.reset_armed = true;
                self.flash_msg("MENU AGAIN: RESET");
            }
            9 => {
                self.shutdown(syst);
                cortex_m::peripheral::SCB::sys_reset();
            }
            _ => {}
        }
    }

    /// Called from the main loop: streams the dump and drains the monitor.
    pub fn poll_dev(&mut self) {
        if let Some(pos) = self.dev.dump {
            let (_, addr, len) = AREAS[self.dev.area as usize];
            let n = ((len - pos) as usize).min(CHUNK);
            let mut b = [0u8; CHUNK];
            self.cal.read_raw(addr + pos, &mut b[..n]);
            crate::hal::uart::write_bytes(&b[..n]);
            self.dev.crc = crc_update(self.dev.crc, &b[..n]);
            let pos = pos + n as u32;
            if pos >= len {
                crate::hal::uart::write_bytes(&self.dev.crc.to_le_bytes());
                self.dev.dump = None;
                self.dev.dump_done = true;
                self.flash_msg("DUMP SENT");
            } else {
                self.dev.dump = Some(pos);
            }
            self.last_activity_ms = crate::app::now_ms();
        }
        if self.screen == Screen::List(ListKind::Uart) {
            while let Some(c) = crate::hal::uart::take_byte() {
                self.dev.rx.copy_within(1.., 0);
                self.dev.rx[27] = c;
                self.dev.rx_n = self.dev.rx_n.wrapping_add(1);
            }
        }
    }

    pub(super) fn dev_row(&self, k: ListKind, i: u16, r: &mut Row) {
        match k {
            ListKind::Dev => {
                r.num.u(i as u32 + 1, 2);
                let (label, val): (&str, &str) = match i {
                    0 => ("NOR viewer", ">"),
                    1 => ("Dump area", AREAS[self.dev.area as usize].0),
                    2 => ("UART dump", ""),
                    3 => ("UART monitor", ">"),
                    4 => ("Baud rate", ""),
                    5 => ("RF registers", ">"),
                    6 => ("Last key", ""),
                    7 => ("Reset settings", if self.dev.reset_armed { "AGAIN" } else { "" }),
                    8 => ("Battery ADC", ""),
                    _ => ("Reboot", ""),
                };
                r.label.s(label);
                r.val.s(val);
                match i {
                    2 => {
                        let len = AREAS[self.dev.area as usize].2;
                        match self.dev.dump {
                            Some(p) => {
                                r.val.u((p as u64 * 100 / len as u64) as u32, 1).ch(b'%');
                            }
                            None => {
                                r.val.s(if self.dev.dump_done { "DONE" } else { "START" });
                            }
                        }
                    }
                    4 => {
                        r.val.u(BAUDS[self.dev.baud as usize], 1);
                    }
                    6 => {
                        if let Some((key, kind)) = self.dev.last_key {
                            r.val.s(KEY_NAMES.get(key as usize).copied().unwrap_or("?"));
                            r.val.ch(b' ');
                            r.val.s(&KIND_NAMES.get(kind as usize).copied().unwrap_or("?")[..1]);
                        }
                    }
                    8 => {
                        r.val.u(self.batt_raw() as u32, 1);
                    }
                    _ => {}
                }
            }
            ListKind::Uart => {
                for b in &self.dev.rx[i as usize * 4..i as usize * 4 + 4] {
                    r.label.ch(if (0x20..0x7F).contains(b) { *b } else { b'.' });
                    if r.val.as_str().len() > 0 {
                        r.val.ch(b' ');
                    }
                    super::view::hex8(&mut r.val, *b);
                }
            }
            ListKind::Regs => {
                let a = self.dev.reg_base.wrapping_add(i as u8) & 0x7F;
                r.label.s("REG ");
                let mut h: Buf<12> = Buf::new();
                super::view::hex8(&mut h, a);
                r.label.s(h.as_str());
                r.val.hex16(self.dev.regs[i as usize % 7]);
            }
            _ => {}
        }
    }
}

