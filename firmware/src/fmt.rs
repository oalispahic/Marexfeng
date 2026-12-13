//! Tiny no-`core::fmt` text builder (the 60 KB flash budget has no room
//! for the formatting machinery).

pub struct Buf<const N: usize> {
    b: [u8; N],
    len: usize,
}

impl<const N: usize> Default for Buf<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Buf<N> {
    pub const fn new() -> Self {
        Buf { b: [0; N], len: 0 }
    }

    pub fn as_str(&self) -> &str {
        // Only ASCII is ever pushed.
        unsafe { core::str::from_utf8_unchecked(&self.b[..self.len]) }
    }

    pub fn ch(&mut self, c: u8) -> &mut Self {
        if self.len < N {
            self.b[self.len] = c;
            self.len += 1;
        }
        self
    }

    pub fn s(&mut self, s: &str) -> &mut Self {
        for &c in s.as_bytes() {
            self.ch(c);
        }
        self
    }

    /// Decimal, left-padded with zeros to at least `width` digits.
    pub fn u(&mut self, mut v: u32, width: usize) -> &mut Self {
        let mut tmp = [0u8; 10];
        let mut n = 0;
        loop {
            tmp[n] = b'0' + (v % 10) as u8;
            n += 1;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        while n < width && n < tmp.len() {
            tmp[n] = b'0';
            n += 1;
        }
        while n > 0 {
            n -= 1;
            self.ch(tmp[n]);
        }
        self
    }

    pub fn i(&mut self, v: i32) -> &mut Self {
        if v < 0 {
            self.ch(b'-');
        }
        self.u(v.unsigned_abs(), 1)
    }

    pub fn hex16(&mut self, v: u16) -> &mut Self {
        const H: &[u8; 16] = b"0123456789ABCDEF";
        for sh in [12, 8, 4, 0] {
            self.ch(H[((v >> sh) & 0xF) as usize]);
        }
        self
    }

    /// "145.50000" (MHz with 5 decimals).
    #[allow(dead_code)]
    pub fn freq(&mut self, hz: u32) -> &mut Self {
        self.u(hz / 1_000_000, 1).ch(b'.').u((hz % 1_000_000) / 10, 5)
    }
}
