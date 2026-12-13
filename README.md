# Marex_5RH

Custom firmware for the Baofeng UV-5RH, NRF variant (AT32F421 MCU, FD6818B RF chip). It's written in Rust.

**Status (2026-12-13):** v0.3.0 builds to about 56 KB of the 60 KB limit. v0.2.0 was flashed and runs; **v0.3.0 is not yet tested on the radio.** Follow `docs/FIRST_FLASH.md`.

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

## What's in v0.3.2
- **RX range opened up** to the FD6818B's synthesizer: 18-560 MHz and 740-1000 MHz. **Airband 108-137 MHz is received in AM** automatically ("AIR", "VFO AM"); BAND now cycles 118.000 / 145.500 / 223.500 / 433.500.
- **TX band** setting (RADIO > TX band): CE HAM (default, 144-146 / 430-440), FCC, GB, 400-430, 400-438, PMR446, GMRS/FRS, CA, ALL LOCK, UNLOCK. Airband never transmits. TX outside the PA calibration table is still refused.
- Fix: changing TX power on a channel (RADIO > TX power or `#` on Home) now updates and saves that channel.
- App: 61,000 of 61,440 bytes. **Flash is full.**

## What's in v0.3.1
- Fix: settings now survive a reboot (the settings sector is erased when it holds an older record, every save is read back). Edits save immediately on MENU.
- DEV TOOLS: NOR viewer, UART dump (`make uart-dump`), UART monitor, baud rate, RF register viewer, key tester, battery ADC, settings reset, reboot.
- App is about 60 of 61.4 KB: flash is now full; new features need the NOR overlay slots.

## What's in v0.3.0
- **Channel memory (stock layout, 1000 slots at NOR 0x0000):** your existing channels show up as-is. V/M switches VFO/channel mode per side, UP/DOWN steps through programmed channels, digits jump to a channel number. CHANNEL in the menu lists them, stores the active VFO to the first free slot, and deletes (`*` twice). Unknown stock fields are preserved on write.
- **More stock features:** CTCSS/DCS RX and TX tones, repeater shift and offset, VFO/channel scan, FM broadcast radio with 4 presets and seek, DTMF sending, stopwatch, spectrum view, NOR hex viewer.
- **Backlight colours** match the design's 8 swatches (grey, green, amber, orange, blue, ice, unlit, blue negative).
- **Fixes:** key beep only on press; "NOT YET" toast no longer flickers or hides behind tiles.
- New settings record (`MRX2`): Marex settings reset once on upgrade.
- `tools/channels.py <nor dump>` lists the channels in a dump.

## What was in v0.2.0
- UI rebuilt from the monochrome design (Silkscreen/VT323 pixel fonts, design icons, status bar, title pill, softkeys, toasts), settings lists and edit screens, TX page.
- TX only on 144-146 and 430-440 MHz with valid PA calibration and a 180 s time-out; settings in a CRC-checked wear-levelled record at NOR 0x9000; read-only PC link; hard write-guard on the calibration sector.

## Previewing the UI on a PC
`make preview` renders every screen into `build/preview/` using the same `firmware/src/ui/` code as the radio, with mock data from `tools/ui-preview`.

## Tools

| Command | What |
|---|---|
| `make setup` | Rust target and tools, the wrap tool, and pyserial |
| `make ping PORT=/dev/ttyUSB0` | Bootloader handshake only (radio in flash mode) |
| `make flash PORT=…` | Flash `build/marex-5rh.BF` (or `BF=<file>`) through the stock bootloader |
| `make cps-ping` / `make dump-cal` / `make dump-nor` | These talk to the CFW's programming mode: handshake, calibration dump, 2-pass full NOR dump |
| `make uart-dump PORT=… UART_BAUD=…` | Receive a DEV TOOLS UART dump into `dumps/uart_dump.bin` |
| `make preview` | Render all UI screens to PNG on the PC |
| `tools/unbf.py` | Decrypt vendor .BF files |
| `python3 tools/channels.py dumps/nor_a.bin` | List the channels stored in a NOR dump |

Code origins and licenses are in `UPSTREAM.md`. The project is GPL-3.0.

## Safety
- `make flash` never touches the bootloader, so a bad build can always be re-flashed.
- Calibration lives in the NOR at 0xF000–0xFFFF. Firmware must never write it. Your verified dumps are in `dumps/` on the server.
