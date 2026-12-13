#![no_std]
#![no_main]

//! Marex 5RH: custom firmware for the Baofeng UV-5RH (NRF / FD6818B).
//! Hardware layer (board, hal, drivers, device) comes from the K61 "aura"
//! lineage as ported to the 5RH (see UPSTREAM.md); app/ui/settings/cps are
//! Marex code.

mod app;
#[allow(dead_code)] // upstream hardware layer: not every helper is used yet
mod board;
#[allow(dead_code)]
mod cal;
mod channels;
#[allow(dead_code)] // upstream hardware layer: not every helper is used yet
mod cps;
#[allow(dead_code)] // upstream hardware layer: not every helper is used yet
mod device;
#[allow(dead_code)] // upstream hardware layer: not every helper is used yet
mod drivers;
mod fmt;
#[allow(dead_code)] // upstream hardware layer: not every helper is used yet
mod hal;
mod settings;
mod ui;

use at32f421_pac as pac;
use cortex_m_rt::entry;
use panic_halt as _;

use device::radio::{AniConfig, ChannelConfig, Modulation, Radio, SubAudio};
use drivers::fd6818b::Fd6818;
use drivers::norflash::NorFlash;
use hal::clock::{self, SCLK_HZ};

const CYCLES_PER_MS: u32 = SCLK_HZ / 1_000;

fn delay_ms(ms: u32) {
    cortex_m::asm::delay(ms.saturating_mul(CYCLES_PER_MS));
}

#[entry]
fn main() -> ! {
    let dp = unsafe { pac::Peripherals::steal() };
    let mut cp = cortex_m::Peripherals::take().unwrap();

    cp.SYST.disable_interrupt();
    cp.SYST.disable_counter();
    let nvic = unsafe { &*cortex_m::peripheral::NVIC::PTR };
    for reg in nvic.icer.iter() {
        unsafe { reg.write(0xFFFF_FFFF) };
    }
    for reg in nvic.icpr.iter() {
        unsafe { reg.write(0xFFFF_FFFF) };
    }

    unsafe { cp.SCB.vtor.write(0x0800_1000) };

    // GPIOF clock for PF6 (power self-latch)
    dp.crm.ahben().modify(|_, w| w.gpiofen().set_bit());
    let _ = dp.crm.ahben().read();

    // PF6 = power self-latch, driven high
    board::init_power_latch_pin(&dp.gpiof);
    board::set_power_latch(&dp.gpiof, true);

    clock::configure_system_clock(&dp.crm, &dp.flash);

    // Remaining clocks: GPIOA/B/C + USART1 + SPI1 (calibration flash)
    dp.crm.ahben().modify(|_, w| {
        w.gpioaen()
            .set_bit()
            .gpioben()
            .set_bit()
            .gpiocen()
            .set_bit()
    });
    dp.crm.apb2en().modify(|_, w| {
        w.usart1en().set_bit().spi1en().set_bit().adcen().set_bit()
    });
    dp.crm
        .apb1en()
        .modify(|_, w| w.spi2en().set_bit().tmr14en().set_bit());
    let _ = dp.crm.ahben().read();

    // PA0/PA1 analog mode for the VOX mic level / battery voltage ADC
    dp.gpioa
        .cfgr()
        .modify(|_, w| unsafe { w.iomc0().bits(0b11).iomc1().bits(0b11) });
    dp.gpioa
        .pull()
        .modify(|_, w| unsafe { w.pull0().bits(0b00).pull1().bits(0b00) });

    // TMR14 free-running 100us tick, backing `device::keypad::Keypad`'s
    // debounce/long-press/repeat timing (`hal/uptime.rs`).
    hal::uptime::init();

    // PB0 = power key / detect input
    board::init_power_key_pin(&dp.gpiob);

    // PA9 = USART1_TX (AF mux 1).
    board::init_debug_uart_tx_pin(&dp.gpioa);

    // PA10 = PTT, input with pull-up.
    board::init_ptt_rxd_pin(&dp.gpioa);

    // PA13/PA14 = TX/RX indicator LEDs
    board::init_tx_rx_led_pins(&dp.gpioa);
    board::set_tx_led(&dp.gpioa, false);
    board::set_rx_led(&dp.gpioa, false);

    // PB7 = audio amp enable, push-pull output, driven high (amp on) to start.
    board::init_speaker_switch_pin(&dp.gpiob);
    board::set_speaker_switch(&dp.gpiob, true);

    // RFIC bus pins.
    board::init_fd6818_pins(&dp.gpioa, &dp.gpioc);

    // Calibration flash: SPI1 master, mode 0, software CS, 8-bit frames,
    // ~3.4 MHz (SCLK_HZ / 32) -- plenty slow/safe for a JEDEC SPI-NOR read.
    board::init_norflash_pins(&dp.gpioa);
    dp.spi1.ctrl2().write(|w| w.mdiv3().clear_bit());
    dp.spi1.ctrl1().write(|w| unsafe {
        w.msten()
            .set_bit()
            .clkpha()
            .clear_bit()
            .clkpol()
            .clear_bit()
            .mdiv2_0()
            .bits(0b100)
            .ltf()
            .clear_bit()
            .swcsen()
            .set_bit()
            .swcsil()
            .set_bit()
            .fbn()
            .clear_bit()
            .spien()
            .set_bit()
    });

    board::init_lcd_control_pins(&dp.gpiob);
    board::init_lcd_backlight_pin(&dp.gpioa);
    dp.spi2.ctrl1().write(|w| unsafe {
        w.msten()
            .set_bit()
            .mdiv2_0()
            .bits(2)
            .swcsen()
            .set_bit()
            .swcsil()
            .set_bit()
    });
    dp.spi2.ctrl1().modify(|_, w| w.spien().set_bit());

    // Keypad matrix
    board::init_keypad_pins(&dp.gpiob);
    board::init_side_key2_pin(&dp.gpioa);

    // uart
    let div: u16 = 1042;
    dp.usart1.baudr().write(|w| unsafe { w.div().bits(div) });
    dp.usart1.ctrl1().write(|w| {
        w.uen()
            .set_bit()
            .rdbfien()
            .set_bit()
            .ten()
            .set_bit()
            .ren()
            .set_bit()
    });

    unsafe { cortex_m::peripheral::NVIC::unmask(pac::Interrupt::USART1) };
    unsafe { cortex_m::interrupt::enable() };

    let mut display = device::display::Display::new(&dp.gpiob, &dp.spi2);
    display.init(&mut cp.SYST);
    ui::clear(display.as_draw_target(), 0);
    let backlight = device::display::Backlight::new(&dp.gpioa);

    let mut rfic = Fd6818::new(&dp.gpioa, &dp.gpioc);
    let chip_id = rfic.chip_id(&mut cp.SYST);
    rfic.init(&mut cp.SYST);

    let nor = NorFlash::new(&dp.gpioa, &dp.spi1);
    let mut cal = cal::Calibration::new(nor);
    let cal_ok = cal.present();
    if cal_ok {
        let blk = cal.block();
        rfic.set_xtal_adjust(blk[6]);
        rfic.set_audio_calibration(blk[0], blk[1], blk[2], blk[3], blk[4]);
        rfic.set_squelch_cal(cal.squelch());
    }
    rfic.apply_af_calibration(&mut cp.SYST, 0, 0, 0, 0);

    let settings = settings::Settings::load(&mut cal.nor);
    let cfg = ChannelConfig {
        freq_hz: settings.freq(),
        tx_freq_hz: settings.freq(),
        wide_band: settings.wide,
        power: settings.power,
        subaudio_tx: SubAudio::None,
        subaudio_rx: SubAudio::None,
        modulation: Modulation::Fm,
    };
    let radio = Radio::new(rfic, &dp.gpioa, &dp.gpiob, &dp.adc, cfg, AniConfig::from_raw([0, 0, 0], 0));

    // RDA5807 FM chip is not used by the MVP; keep its clock line defined.
    board::init_rda5807_scl_pin(&dp.gpioc);

    let keypad = device::keypad::Keypad::new(&dp.gpioa, &dp.gpiob);
    let flashlight = device::flashlight::Flashlight::new(&dp.gpiof);

    let fm_radio = device::fm_radio::FmRadio::new(&dp.gpioa, &dp.gpioc);
    let mut app = app::App::new(radio, keypad, flashlight, fm_radio, cal, settings, chip_id, cal_ok);
    app.start(&mut cp.SYST);

    ui::draw_boot(display.as_draw_target(), app.settings.theme, chip_id, cal_ok);
    backlight.on();
    delay_ms(900);

    let mut ui_state = ui::UiState::new();
    let mut cps_handshake = cps::HandshakeDetector::new();
    let mut tick: u32 = 0;

    loop {
        // Power key: RF off, persist, drop the self-latch.
        if board::read_power_key(&dp.gpiob) {
            delay_ms(50);
            if board::read_power_key(&dp.gpiob) {
                app.shutdown(&mut cp.SYST);
                ui::clear(display.as_draw_target(), app.settings.theme);
                board::set_power_latch(&dp.gpiof, false);
                loop {
                    cortex_m::asm::wfi();
                }
            }
        }

        app.poll_dev();
        if !app.uart_busy() && cps_handshake.poll() {
            app.prepare_for_pc(&mut cp.SYST);
            ui::draw_pc_link(display.as_draw_target(), app.settings.theme);
            let cal = app.cal_mut();
            cps::run_session(&mut cp.SYST, |addr, buf| cal.read_raw(addr, buf));
        }

        app.poll_keys(&mut cp.SYST);
        app.poll_ptt(&mut cp.SYST);

        if tick % 5 == 0 {
            app.poll_radio(&mut cp.SYST);
            app.poll_timers(&mut cp.SYST);
            board::set_lcd_backlight(&dp.gpioa, app.backlight_on());
        }
        if tick % 15 == 0 {
            ui::draw(display.as_draw_target(), &app, &mut ui_state);
        }

        tick = tick.wrapping_add(1);
        delay_ms(2);
    }
}
