//! What the UI shows: App -> ui::Src.

use super::*;
use crate::ui::{
    EditInfo, FmInfo, ListInfo, Page, Row, RxInfo, ScanInfo, SpecInfo, Src, Status, TimerInfo,
    TxInfo, Vfo, NO_CUR,
};

const SIDES: [&str; 2] = ["A", "B"];

pub(super) fn hex8<const N: usize>(b: &mut Buf<N>, v: u8) {
    const H: &[u8; 16] = b"0123456789ABCDEF";
    b.ch(H[(v >> 4) as usize]).ch(H[(v & 15) as usize]);
}

impl App<'_> {
    fn segs(&self) -> u8 {
        s_segments(self.rssi_dbm())
    }

    fn info_text(&self, b: &mut Buf<10>) {
        match self.settings.status_info {
            StatusInfo::Voltage => {
                let cv = self.battery_cv();
                b.u(cv / 100, 1).ch(b'.').u((cv % 100) / 10, 1).ch(b'V');
            }
            StatusInfo::Uptime => {
                let s = self.uptime_s();
                b.u(s / 3600, 1).ch(b':').u((s / 60) % 60, 2).ch(b':').u(s % 60, 2);
            }
        }
    }

    /// Channel name, or its band name when unnamed.
    fn ch_name(c: &Channel, b: &mut Buf<12>) {
        let n = channels::name_str(&c.name);
        if n.is_empty() {
            b.s(band_name(c.rx_hz));
        } else {
            b.s(n);
        }
    }

    fn list_kind(&self) -> ListKind {
        match self.screen {
            Screen::List(k) | Screen::Edit(k) => k,
            _ => ListKind::Info,
        }
    }
}

impl Src for App<'_> {
    fn theme(&self) -> u8 {
        if let Screen::Edit(k) = self.screen {
            if settings_of(k)[self.list_idx as usize] == Setting::Theme {
                return self.edit_val; // live preview while choosing
            }
        }
        self.settings.theme
    }

    fn page(&self) -> Page {
        if self.transmitting {
            return Page::Tx;
        }
        if self.show_full_rx() {
            return Page::Rx;
        }
        match self.screen {
            Screen::Home | Screen::Entry => Page::Home,
            Screen::Menu => Page::Menu,
            Screen::List(_) => Page::List,
            Screen::Edit(_) => Page::Edit,
            Screen::Scan => Page::Scan,
            Screen::Fm => Page::Fm,
            Screen::Dtmf => Page::Dtmf,
            Screen::Timer => Page::Timer,
            Screen::Spectrum => Page::Spectrum,
        }
    }

    fn status(&self) -> Status {
        let sig = if self.transmitting {
            4
        } else if self.audio_open {
            ((self.segs() as u32 + 2) / 3).min(4) as u8
        } else {
            0
        };
        let cv = self.battery_cv();
        let batt = if cv >= 800 { 3 } else if cv >= 750 { 2 } else if cv >= 700 { 1 } else { 0 };
        let mut info: Buf<10> = Buf::new();
        self.info_text(&mut info);
        Status {
            sig,
            power: self.tx_power_idx(),
            monitor: self.monitor,
            torch: self.torch,
            locked: self.locked,
            batt,
            info,
        }
    }

    fn softkeys(&self) -> [&'static str; 3] {
        if self.transmitting {
            return ["", "RELEASE PTT", ""];
        }
        if self.show_full_rx() {
            return ["", "SQL OPEN", ""];
        }
        match self.screen {
            Screen::Home => ["MENU", if self.settings.mr[self.side()] { "CH UP/DN" } else { "TUNE" }, ""],
            Screen::Entry => ["ENTER", "* DEL", "CLEAR"],
            Screen::Menu => ["SELECT", "UP/DN", "BACK"],
            Screen::List(ListKind::Weather) => ["TUNE", "UP/DN", "BACK"],
            Screen::List(ListKind::Info) => ["", "", "BACK"],
            Screen::List(ListKind::Channels) => {
                if self.list_idx == 0 {
                    ["STORE", "UP/DN", "BACK"]
                } else {
                    ["USE", "* DELETE", "BACK"]
                }
            }
            Screen::List(ListKind::Nor) => ["JUMP", "*/# PAGE", "BACK"],
            Screen::List(ListKind::Dev) => ["SELECT", "UP/DN", "BACK"],
            Screen::List(ListKind::Uart) => ["CLEAR", "", "BACK"],
            Screen::List(ListKind::Regs) => ["READ", "*/# PAGE", "BACK"],
            Screen::List(_) => ["EDIT", "UP/DN", "BACK"],
            Screen::Edit(_) => ["SAVE", "CHANGE", "CANCEL"],
            Screen::Scan => [if self.scan_paused { "RESUME" } else { "PAUSE" }, "DIRECTION", "STOP"],
            Screen::Fm => ["PRESET", "*/# SEEK", "EXIT"],
            Screen::Dtmf => ["SEND", "", if self.dtmf.as_str().is_empty() { "BACK" } else { "CLEAR" }],
            Screen::Timer => [
                if self.sw_running { "STOP" } else { "START" },
                "* LAP",
                if self.sw_running || self.stopwatch_ms() > 0 { "RESET" } else { "BACK" },
            ],
            Screen::Spectrum => ["TUNE", "*/# SPAN", "BACK"],
        }
    }

    fn toast(&self) -> Option<&'static str> {
        self.msg
    }

    fn vfo(&self, i: u8) -> Vfo {
        let i = (i & 1) as usize;
        let active = i == self.side();
        let ch = if self.settings.mr[i] { self.ch[i].as_ref() } else { None };
        let entry = if active && self.screen == Screen::Entry {
            let mut e: Buf<8> = Buf::new();
            for k in 0..self.entry_len as usize {
                e.ch(b'0' + self.entry[k]);
            }
            Some(e)
        } else {
            None
        };
        let meter = if active
            && self.audio_open
            && !self.transmitting
            && self.settings.rx_display == RxDisplay::RssiBar
        {
            Some(self.segs())
        } else {
            None
        };
        let mut name: Buf<12> = Buf::new();
        let mut mode: Buf<8> = Buf::new();
        let mut tone: Buf<12> = Buf::new();
        let mut shift: Buf<8> = Buf::new();
        let (hz, power, wide, step) = match ch {
            Some(c) => {
                Self::ch_name(c, &mut name);
                mode.s("CH ").u(self.settings.slot[i] as u32, 3);
                if c.tx_tone != 0 {
                    channels::tone_label(c.tx_tone, &mut tone);
                }
                if c.tx_hz != c.rx_hz {
                    let (sign, d) = if c.tx_hz > c.rx_hz { (b'+', c.tx_hz - c.rx_hz) } else { (b'-', c.rx_hz - c.tx_hz) };
                    shift.ch(sign).u(d / 1_000_000, 1).ch(b'.').u((d / 1000) % 1000, 3);
                }
                (c.rx_hz, ch_power(c.power), !c.narrow, "")
            }
            None => {
                let hz = self.settings.vfo[i];
                name.s(band_name(hz));
                mode.s(if super::is_air(hz) { "VFO AM" } else { "VFO" });
                if self.settings.tx_tone != 0 {
                    channels::tone_label(channels::tone_code(self.settings.tx_tone), &mut tone);
                }
                if self.settings.shift != 0 {
                    let k = OFFSETS_KHZ[self.settings.offset_idx as usize % OFFSETS_KHZ.len()];
                    shift.ch(if self.settings.shift == 1 { b'+' } else { b'-' });
                    shift.u(k / 1000, 1).ch(b'.').u(k % 1000, 3);
                }
                (
                    hz,
                    power_idx(self.settings.power),
                    self.settings.wide,
                    STEP_LABELS[self.settings.step_idx as usize % 6],
                )
            }
        };
        Vfo { side: SIDES[i], active, hz, entry, name, mode, power, wide, step, tone, shift, meter }
    }

    fn menu_idx(&self) -> u8 {
        self.menu_idx
    }

    fn list(&self) -> ListInfo {
        let k = self.list_kind();
        let mut right: Buf<12> = Buf::new();
        let (title, num_w, cur) = match k {
            ListKind::Radio => ("RADIO SET", 16, self.list_idx),
            ListKind::Display => ("DISPLAY", 16, self.list_idx),
            ListKind::Weather => ("WEATHER", 24, self.list_idx),
            ListKind::Info => ("INFO", 0, NO_CUR),
            ListKind::Channels => ("CHANNELS", 24, self.list_idx),
            ListKind::Dev => ("DEV TOOLS", 16, self.list_idx),
            ListKind::Uart => {
                right.u(self.dev.rx_n, 1).s("B");
                ("UART RX", 0, NO_CUR)
            }
            ListKind::Regs => ("RF REGS", 0, NO_CUR),
            ListKind::Nor => {
                right.s("@");
                let a = self.nor_addr;
                hex8(&mut right, (a >> 16) as u8);
                hex8(&mut right, (a >> 8) as u8);
                hex8(&mut right, a as u8);
                ("NOR", 0, NO_CUR)
            }
        };
        ListInfo { title, right, len: self.list_len(k), cur, num_w }
    }

    fn row(&self, i: u16) -> Row {
        let mut r = Row::default();
        match self.list_kind() {
            ListKind::Weather => {
                let f = WX_FREQS[i as usize];
                r.num.s("WX").u(i as u32 + 1, 1);
                r.label.u(f / 1_000_000, 3).ch(b'.').u((f / 1000) % 1000, 3).s(" MHz");
                if f == self.rx_hz() {
                    r.val.s("TUNED");
                }
            }
            ListKind::Info => match i {
                0 => {
                    r.label.s("Model");
                    r.val.s("UV-5RH");
                }
                1 => {
                    r.label.s("Firmware");
                    r.val.s(env!("CARGO_PKG_VERSION"));
                }
                2 => {
                    r.label.s("Build");
                    r.val.s(env!("MAREX_GIT_REV"));
                }
                3 => {
                    r.label.s("RF chip");
                    r.val.hex16(self.chip_id);
                }
                4 => {
                    r.label.s("Calibration");
                    r.val.s(if self.cal_ok { "OK" } else { "MISSING" });
                }
                5 => {
                    r.label.s("Channels");
                    r.val.u(self.index.count as u32, 1).s("/1000");
                }
                6 => {
                    r.label.s("Battery");
                    let cv = self.battery_cv();
                    r.val.u(cv / 100, 1).ch(b'.').u(cv % 100, 2).ch(b'V');
                }
                _ => {
                    r.label.s("Uptime");
                    let s = self.uptime_s();
                    r.val.u(s / 3600, 1).ch(b':').u((s / 60) % 60, 2).ch(b':').u(s % 60, 2);
                }
            },
            ListKind::Channels => {
                if i == 0 {
                    r.num.s("+");
                    r.label.s("Store ");
                    r.label.s(SIDES[self.side()]);
                    r.label.s(" here");
                    return r;
                }
                let top = ui::list_top(self.index.count + 1, self.list_idx);
                if let Some(Some(c)) = self.ch_rows.get(i.wrapping_sub(top) as usize) {
                    r.num.u(c.slot as u32, 3);
                    let n = channels::name_str(&c.name);
                    if n.is_empty() {
                        r.label.s(band_name(c.rx_hz));
                    } else {
                        r.label.s(n);
                    }
                    r.val.u(c.rx_hz / 1_000_000, 3).ch(b'.').u((c.rx_hz / 1000) % 1000, 3);
                }
            }
            k @ (ListKind::Dev | ListKind::Uart | ListKind::Regs) => self.dev_row(k, i, &mut r),
            ListKind::Nor => {
                let a = self.nor_addr + i as u32 * NOR_ROW;
                let mut l: Buf<12> = Buf::new();
                hex8(&mut l, (a >> 16) as u8);
                hex8(&mut l, (a >> 8) as u8);
                hex8(&mut l, a as u8);
                r.label.s(l.as_str());
                for (k, &b) in self.nor_rows[i as usize % 7].iter().enumerate() {
                    if k > 0 {
                        r.val.ch(b' ');
                    }
                    hex8(&mut r.val, b);
                }
            }
            k => {
                let it = settings_of(k)[i as usize];
                r.num.u(i as u32 + 1, 2);
                r.label.s(it.short());
                it.label(self.setting_value(it), &mut r.val);
            }
        }
        r
    }

    fn edit(&self) -> EditInfo {
        let k = self.list_kind();
        let it = settings_of(k)[(self.list_idx as usize).min(settings_of(k).len().saturating_sub(1))];
        let mut val: Buf<12> = Buf::new();
        it.label(self.edit_val, &mut val);
        EditInfo {
            num: self.list_idx as u8 + 1,
            code: it.code(),
            name: it.name(),
            val,
            desc: it.desc(),
            n: it.choices(),
            cur: self.edit_val,
        }
    }

    fn rx(&self) -> RxInfo {
        let hz = self.rx_hz();
        RxInfo {
            side: SIDES[self.side()],
            hz,
            name: band_name(hz),
            segs: self.segs(),
            dbm: self.rssi_dbm(),
            monitor: self.monitor,
        }
    }

    fn tx(&self) -> TxInfo {
        let hz = self.tx_hz();
        TxInfo {
            side: SIDES[self.side()],
            hz,
            name: band_name(hz),
            power: self.tx_power_idx(),
            elapsed_s: (TOT_MS / 1000).saturating_sub(self.tx_remaining_s()),
            tot_s: TOT_MS / 1000,
        }
    }

    fn scan(&self) -> ScanInfo {
        let hz = self.rx_hz();
        let s = self.side();
        let (lo, hi) = band_of(hz).map_or((hz, hz), |b| (b.low_hz, b.high_hz));
        let status = if self.scan_paused {
            "PAUSED"
        } else if self.audio_open || self.scan_hold_until != 0 {
            "BUSY: HOLDING"
        } else if self.settings.mr[s] {
            "SCANNING CHANNELS"
        } else {
            match self.settings.step_idx {
                0 => "SCANNING 5K",
                1 => "SCANNING 6.25K",
                2 => "SCANNING 10K",
                3 => "SCANNING 12.5K",
                4 => "SCANNING 25K",
                _ => "SCANNING 100K",
            }
        };
        ScanInfo {
            hz,
            ch: if self.settings.mr[s] { Some(self.settings.slot[s]) } else { None },
            status,
            lo_hz: lo,
            hi_hz: hi,
            up: self.scan_up,
            hits: self.hits,
            nhits: self.nhits,
        }
    }

    fn fm(&self) -> FmInfo {
        FmInfo { f: self.settings.fm, presets: self.settings.fm_presets, preset: self.fm_preset }
    }

    fn dtmf(&self) -> Buf<16> {
        let mut b: Buf<16> = Buf::new();
        b.s(self.dtmf.as_str());
        b
    }

    fn timer(&self) -> TimerInfo {
        TimerInfo { ms: self.stopwatch_ms(), running: self.sw_running, laps: self.laps, nlaps: self.nlaps }
    }

    fn spectrum(&self) -> SpecInfo {
        SpecInfo {
            center_hz: self.spec_center,
            step_hz: STEPS_HZ[self.spec_step_idx as usize % STEPS_HZ.len()],
            levels: self.spec,
        }
    }
}
