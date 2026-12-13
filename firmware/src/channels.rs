//! Channel memory in the stock layout (same as the bf-5rh/K6 lineage):
//! 1000 slots x 32 bytes at NOR 0x0000. Reads the channels the radio
//! already has; writes go through a two-stage read-modify-write of the
//! 4 KB sector via the scratch sector at 0xD000.
//!
//! Record: rx BCD[4] (10 Hz units, little-endian BCD pairs), tx BCD[4],
//! rx tone u16, tx tone u16, dtmf group, ptt id, power (0 H, 1 M, 2 L),
//! flags (0x40 narrow, 0x08 busy lock, 0x04 scan add), decoder u32,
//! name[12].

use crate::drivers::norflash::{NorFlash, PAGE_SIZE, SECTOR_SIZE};

pub const COUNT: u16 = 1000;
const BASE: u32 = 0x0000;
const SIZE: usize = 32;
const SCRATCH: u32 = 0xD000;

#[derive(Clone, Copy)]
pub struct Channel {
    pub rx_hz: u32,
    pub tx_hz: u32,
    /// Tone codes: 0 none, 1..=105 DCS-N index, 106..=210 DCS-I, >250 CTCSS (0.1 Hz).
    pub rx_tone: u16,
    pub tx_tone: u16,
    /// 0 = HIGH, 1 = MID, 2 = LOW (stock order).
    pub power: u8,
    pub narrow: bool,
    pub name: [u8; 12],
}

fn bcd(b: u8) -> Option<u32> {
    let (h, l) = (b >> 4, b & 0x0F);
    if h > 9 || l > 9 {
        None
    } else {
        Some((h * 10 + l) as u32)
    }
}

fn bcd4_to_hz(b: &[u8]) -> Option<u32> {
    let v = bcd(b[3])? * 1_000_000 + bcd(b[2])? * 10_000 + bcd(b[1])? * 100 + bcd(b[0])?;
    Some(v * 10)
}

fn hz_to_bcd4(hz: u32) -> [u8; 4] {
    let d = hz / 10;
    let e = |v: u32| (((v / 10) << 4) | (v % 10)) as u8;
    [e(d % 100), e((d / 100) % 100), e((d / 10_000) % 100), e(d / 1_000_000)]
}

fn addr(slot: u16) -> u32 {
    BASE + slot as u32 * SIZE as u32
}

fn decode(b: &[u8; SIZE]) -> Option<Channel> {
    let rx = bcd4_to_hz(&b[0..4])?;
    if rx < 18_000_000 || rx > 1_000_000_000 {
        return None;
    }
    let tx = bcd4_to_hz(&b[4..8]).unwrap_or(rx);
    let mut name = [0u8; 12];
    name.copy_from_slice(&b[20..32]);
    Some(Channel {
        rx_hz: rx,
        tx_hz: if tx == 0 { rx } else { tx },
        rx_tone: u16::from_le_bytes([b[8], b[9]]),
        tx_tone: u16::from_le_bytes([b[10], b[11]]),
        power: b[14].min(2),
        narrow: b[15] & 0x40 != 0,
        name,
    })
}

pub fn read(nor: &mut NorFlash, slot: u16) -> Option<Channel> {
    if slot >= COUNT {
        return None;
    }
    let mut b = [0u8; SIZE];
    nor.read_bytes(addr(slot), &mut b);
    decode(&b)
}

/// Bitmap of programmed slots (1000 bits).
pub struct Index {
    bits: [u8; 125],
    pub count: u16,
}

impl Index {
    pub const fn new() -> Self {
        Index { bits: [0; 125], count: 0 }
    }

    pub fn scan(&mut self, nor: &mut NorFlash) {
        self.bits = [0; 125];
        self.count = 0;
        let mut b = [0u8; 8];
        for s in 0..COUNT {
            nor.read_bytes(addr(s), &mut b);
            if bcd4_to_hz(&b[0..4]).map_or(false, |f| f >= 18_000_000 && f <= 1_000_000_000) {
                self.set(s, true);
            }
        }
    }

    pub fn has(&self, s: u16) -> bool {
        s < COUNT && self.bits[(s / 8) as usize] & (1 << (s % 8)) != 0
    }

    pub fn set(&mut self, s: u16, on: bool) {
        if s >= COUNT || self.has(s) == on {
            return;
        }
        let m = 1 << (s % 8);
        if on {
            self.bits[(s / 8) as usize] |= m;
            self.count += 1;
        } else {
            self.bits[(s / 8) as usize] &= !m;
            self.count -= 1;
        }
    }

    /// Next programmed slot after `from` (wrapping), if any.
    pub fn step(&self, from: u16, up: bool) -> Option<u16> {
        let mut s = from;
        for _ in 0..COUNT {
            s = if up { (s + 1) % COUNT } else { (s + COUNT - 1) % COUNT };
            if self.has(s) {
                return Some(s);
            }
        }
        None
    }

    /// The `n`-th programmed slot (0-based).
    pub fn nth(&self, n: u16) -> Option<u16> {
        let mut k = 0;
        for s in 0..COUNT {
            if self.has(s) {
                if k == n {
                    return Some(s);
                }
                k += 1;
            }
        }
        None
    }

    /// Position of slot `s` among programmed slots.
    pub fn rank(&self, s: u16) -> u16 {
        (0..s.min(COUNT)).filter(|&i| self.has(i)).count() as u16
    }

    pub fn first_free(&self) -> Option<u16> {
        (1..COUNT).find(|&s| !self.has(s))
    }
}

/// Replace one record, keeping every other byte of its 4 KB sector.
fn write_record(nor: &mut NorFlash, slot: u16, rec: &[u8; SIZE]) {
    let a = addr(slot);
    let sector = a - a % SECTOR_SIZE;
    let off = (a - sector) as usize;
    let mut page = [0u8; PAGE_SIZE];
    // stage 1: sector -> scratch, patched
    nor.erase_sector(SCRATCH);
    let mut p = 0usize;
    while p < SECTOR_SIZE as usize {
        nor.read_bytes(sector + p as u32, &mut page);
        if off >= p && off < p + PAGE_SIZE {
            page[off - p..off - p + SIZE].copy_from_slice(rec);
        }
        nor.write_bytes(SCRATCH + p as u32, &page);
        p += PAGE_SIZE;
    }
    // stage 2: scratch -> sector
    nor.erase_sector(sector);
    p = 0;
    while p < SECTOR_SIZE as usize {
        nor.read_bytes(SCRATCH + p as u32, &mut page);
        nor.write_bytes(sector + p as u32, &page);
        p += PAGE_SIZE;
    }
}

pub fn write(nor: &mut NorFlash, slot: u16, c: &Channel) {
    let mut b = [0xFFu8; SIZE];
    nor.read_bytes(addr(slot), &mut b);
    let fresh = decode(&b).is_none();
    b[0..4].copy_from_slice(&hz_to_bcd4(c.rx_hz));
    b[4..8].copy_from_slice(&hz_to_bcd4(c.tx_hz));
    b[8..10].copy_from_slice(&c.rx_tone.to_le_bytes());
    b[10..12].copy_from_slice(&c.tx_tone.to_le_bytes());
    if fresh {
        b[12] = 0x1F; // no ANI target
        b[13] = 0; // PTT-ID off
        b[15] = 0x04; // scan add
        b[16..20].copy_from_slice(&[0; 4]);
    }
    b[14] = c.power;
    b[15] = (b[15] & !0x40) | if c.narrow { 0x40 } else { 0 };
    b[20..32].copy_from_slice(&c.name);
    write_record(nor, slot, &b);
}

pub fn delete(nor: &mut NorFlash, slot: u16) {
    write_record(nor, slot, &[0xFF; SIZE]);
}

/// Channel name as text, or "" when unnamed.
pub fn name_str(n: &[u8; 12]) -> &str {
    let end = n.iter().position(|&b| b == 0 || b == 0xFF).unwrap_or(12);
    let s = core::str::from_utf8(&n[..end]).unwrap_or("");
    s.trim_end()
}

// ---- tones (stock codes) ----

pub const CTCSS: [u16; 50] = [
    670, 693, 719, 744, 770, 797, 825, 854, 885, 915, 948, 974, 1000, 1035,
    1072, 1109, 1148, 1188, 1230, 1273, 1318, 1365, 1413, 1462, 1514, 1567,
    1598, 1622, 1655, 1679, 1713, 1738, 1773, 1799, 1835, 1862, 1899, 1928,
    1966, 1995, 2035, 2065, 2107, 2181, 2257, 2291, 2336, 2418, 2503, 2541,
];

pub const DCS: [u16; 105] = [
    0o023, 0o025, 0o026, 0o031, 0o032, 0o036, 0o043, 0o047, 0o051, 0o053,
    0o054, 0o065, 0o071, 0o072, 0o073, 0o074, 0o114, 0o115, 0o116, 0o122,
    0o125, 0o131, 0o132, 0o134, 0o143, 0o145, 0o152, 0o155, 0o156, 0o162,
    0o165, 0o172, 0o174, 0o205, 0o212, 0o223, 0o225, 0o226, 0o243, 0o244,
    0o245, 0o246, 0o251, 0o252, 0o255, 0o261, 0o263, 0o265, 0o266, 0o271,
    0o274, 0o306, 0o311, 0o315, 0o325, 0o331, 0o332, 0o343, 0o346, 0o351,
    0o356, 0o364, 0o365, 0o371, 0o411, 0o412, 0o413, 0o423, 0o431, 0o432,
    0o445, 0o446, 0o452, 0o454, 0o455, 0o462, 0o464, 0o465, 0o466, 0o503,
    0o506, 0o516, 0o523, 0o526, 0o532, 0o546, 0o565, 0o606, 0o612, 0o624,
    0o627, 0o631, 0o632, 0o645, 0o654, 0o662, 0o664, 0o703, 0o712, 0o723,
    0o731, 0o732, 0o734, 0o743, 0o754,
];

/// Tone menu index (0 off, 1..=50 CTCSS, 51..=155 DCS-N) <-> stock code.
pub const TONE_CHOICES: u8 = 1 + 50 + 105;

pub fn tone_code(i: u8) -> u16 {
    match i {
        0 => 0,
        1..=50 => CTCSS[i as usize - 1],
        _ => (i as u16 - 50).min(105),
    }
}

/// "OFF", "88.5", "D023N", "D023I".
pub fn tone_label(code: u16, b: &mut crate::fmt::Buf<12>) {
    if code > 250 {
        b.u(code as u32 / 10, 1).ch(b'.').u(code as u32 % 10, 1);
    } else if (1..=210).contains(&code) {
        let (i, inv) = if code > 105 { (code - 106, true) } else { (code - 1, false) };
        let c = DCS[(i as usize).min(104)];
        b.ch(b'D').u((c >> 6) as u32, 1).u(((c >> 3) & 7) as u32, 1).u((c & 7) as u32, 1);
        b.ch(if inv { b'I' } else { b'N' });
    } else {
        b.s("OFF");
    }
}
