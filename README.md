# Marex_5RH

Custom firmware for the Baofeng UV-5RH, NRF variant (AT32F421 MCU, FD6818B RF chip). It's written in Rust.

**Status (2026-12-13):** MVP v0.1.0 builds to about 24 KB of the 60 KB limit. **It is not yet tested on the radio.** Follow `docs/FIRST_FLASH.md`.

## MVP scope (agreed 2026-12-13)
- **UI:** monochrome design first. The "modern" design comes in a later version.
- **Language:** English only.
- **Receive display:** configurable in Settings. The default is an RSSI bar on Home, and full-screen receive is the alternative.
- **Menu:** scrollable, and includes both Weather (NOAA) and Spectrum.
- **Status bar:** shows battery voltage or uptime, configurable in Settings. There's no clock, because the radio has no RTC.
- Everything else in the design comes after the MVP, except quick wins, which we'll agree on separately.

## Build and flash
```sh
make setup                        # also creates .venv with pyserial; make uses it automatically
make                              # must end with ROUNDTRIP_OK
make flash PORT=/dev/ttyUSB0      # radio in flash mode (side key + power on)
```

## What's in v0.1.0
- **Hardware layer:** the K61 drivers (FD6818B RF, ST7735 LCD, NOR), as ported to the 5RH. A hard write-guard protects the calibration sector.
- **Boot screen:** shows the version, RF chip ID and calibration check.
- **Home screen:** status bar (TX/RX, power, bandwidth, monitor, lock, plus voltage or uptime), big frequency readout, and RSSI bar with S-meter and dBm.
- **Keys:**
  - Frequency entry on the keypad, and UP/DOWN stepping.
  - `*` cycles power, A/B toggles bandwidth, side key 1 is monitor, side key 2 is the flashlight.
  - Hold `#` to lock the keypad.
- **Scrollable menu:** Squelch, Step, TX power, Bandwidth, Status bar, RX display, Backlight, Key beep, Weather (NOAA WX1–7), Spectrum (placeholder), About.
- **Optional full-screen RX view.**
- **TX safety:** TX only on 144–146 and 430–440 MHz, only with valid PA calibration, with a 180 s time-out timer.
- **Settings:** a CRC-checked, wear-levelled record at NOR 0x9000.
- **PC link:** read-only, enough for `make dump-cal` and `make dump-nor`.

## Tools

| Command | What |
|---|---|
| `make setup` | Rust target and tools, the wrap tool, and pyserial |
| `make ping PORT=/dev/ttyUSB0` | Bootloader handshake only (radio in flash mode) |
| `make flash PORT=…` | Flash `build/marex-5rh.BF` (or `BF=<file>`) through the stock bootloader |
| `make cps-ping` / `make dump-cal` / `make dump-nor` | These talk to the CFW's programming mode: handshake, calibration dump, 2-pass full NOR dump |
| `tools/unbf.py` | Decrypt vendor .BF files |

Code origins and licenses are in `UPSTREAM.md`. The project is GPL-3.0.

## Safety
- `make flash` never touches the bootloader, so a bad build can always be re-flashed.
- Calibration lives in the NOR at 0xF000–0xFFFF. Firmware must never write it. Your verified dumps are in `dumps/` on the server.
