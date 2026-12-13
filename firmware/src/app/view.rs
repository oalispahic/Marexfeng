//! What the UI shows: App -> ui::Src.

use super::*;
use crate::ui::{EditInfo, ListInfo, Page, Row, RxInfo, Src, Status, TxInfo, Vfo};

const SIDES: [&str; 2] = ["A", "B"];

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
            power: power_idx(self.settings.power),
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
            Screen::Home => ["MENU", "TUNE", ""],
            Screen::Entry => ["ENTER", "* DEL", "CLEAR"],
            Screen::Menu => ["SELECT", "UP/DN", "BACK"],
            Screen::List(ListKind::Weather) => ["TUNE", "UP/DN", "BACK"],
            Screen::List(ListKind::Info) => ["", "", "BACK"],
            Screen::List(_) => ["EDIT", "UP/DN", "BACK"],
            Screen::Edit(_) => ["SAVE", "CHANGE", "CANCEL"],
        }
    }

    fn toast(&self) -> Option<&'static str> {
        self.msg
    }

    fn vfo(&self, i: u8) -> Vfo {
        let i = (i & 1) as usize;
        let active = i == self.settings.active as usize;
        let hz = self.settings.vfo[i];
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
        Vfo {
            side: SIDES[i],
            active,
            hz,
            entry,
            name: band_name(hz),
            mode: "VFO",
            power: power_idx(self.settings.power),
            wide: self.settings.wide,
            step: ["5K", "6.25K", "10K", "12.5K", "25K", "100K"][self.settings.step_idx as usize % 6],
            meter,
        }
    }

    fn menu_idx(&self) -> u8 {
        self.menu_idx
    }

    fn list(&self) -> ListInfo {
        let k = match self.screen {
            Screen::List(k) | Screen::Edit(k) => k,
            _ => ListKind::Info,
        };
        let (title, num_w, cur) = match k {
            ListKind::Radio => ("RADIO SET", 16, self.list_idx),
            ListKind::Display => ("DISPLAY", 16, self.list_idx),
            ListKind::Weather => ("WEATHER", 24, self.list_idx),
            ListKind::Info => ("INFO", 0, 0xFF),
        };
        ListInfo { title, len: self.list_len(k), cur, num_w }
    }

    fn row(&self, i: u8) -> Row {
        let mut r = Row::default();
        match self.screen {
            Screen::List(ListKind::Weather) => {
                let f = WX_FREQS[i as usize];
                r.num.s("WX").u(i as u32 + 1, 1);
                r.label.u(f / 1_000_000, 3).ch(b'.').u((f / 1000) % 1000, 3).s(" MHz");
                if f == self.settings.freq() {
                    r.val.s("TUNED");
                }
            }
            Screen::List(ListKind::Info) => match i {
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
            Screen::List(k) | Screen::Edit(k) => {
                let it = settings_of(k)[i as usize];
                r.num.u(i as u32 + 1, 2);
                r.label.s(it.short());
                it.label(self.setting_value(it), &mut r.val);
            }
            _ => {}
        }
        r
    }

    fn edit(&self) -> EditInfo {
        let k = match self.screen {
            Screen::Edit(k) => k,
            _ => ListKind::Radio,
        };
        let it = settings_of(k)[self.list_idx as usize];
        let mut val: Buf<12> = Buf::new();
        it.label(self.edit_val, &mut val);
        EditInfo {
            num: self.list_idx + 1,
            code: it.code(),
            name: it.name(),
            val,
            desc: it.desc(),
            n: it.choices(),
            cur: self.edit_val,
        }
    }

    fn rx(&self) -> RxInfo {
        let hz = self.settings.freq();
        RxInfo {
            side: SIDES[self.settings.active as usize & 1],
            hz,
            name: band_name(hz),
            segs: self.segs(),
            dbm: self.rssi_dbm(),
            monitor: self.monitor,
        }
    }

    fn tx(&self) -> TxInfo {
        let hz = self.settings.freq();
        TxInfo {
            side: SIDES[self.settings.active as usize & 1],
            hz,
            name: band_name(hz),
            power: power_idx(self.settings.power),
            elapsed_s: (TOT_MS / 1000).saturating_sub(self.tx_remaining_s()),
            tot_s: TOT_MS / 1000,
        }
    }
}
