# Marex_5RH

Custom firmware for the Baofeng UV-5RH, NRF variant (AT32F421 MCU, FD6818B RF chip). It's written in Rust.

**Status (2026-12-13):** v0.2.0 (UI rebuilt to match the monochrome design) builds to about 38 KB of the 60 KB limit. **It is not yet tested on the radio.** Follow `docs/FIRST_FLASH.md`.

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

## What's in v0.2.0
- **UI matches the monochrome design** (Screen.dc.html, 480x384 canvas = 3x the 160x128 panel):
  - Pixel fonts generated from the design's fonts: Silkscreen for labels and VT323 for numbers (`tools/ui/gen_fonts.py`).
  - Menu icons rasterized from the design's SVGs (`tools/ui/gen_icons.js`).
  - Status bar (signal bars, power tag, MON/TORCH tags, lock, battery, voltage or uptime), title pill, 3-slot softkey bar, toasts.
- **Colour themes:** Menu > DISPLAY > Theme. GREY, BLUE, SAND and GREEN are the design's four tints; NIGHT is a dark variant from the same palette rule. The screen previews the theme live while you choose.
- **Home:** VFO A and B boxes like the design, with a big frequency, band name and tags. While receiving, the active box shows a 15-segment S-meter (or the full-screen RX page, if chosen in DISPLAY > RX view).
- **Menu:** 3x2 icon tiles, 13 items over 3 pages: CHANNEL, SCAN, RADIO, DISPLAY, FM, WEATHER, COPY, DTMF, TIMER, INFO, DEV, TORCH, SPECTRUM. Working now: RADIO, DISPLAY, WEATHER, INFO and TORCH. The rest show "NOT YET".
- **Settings lists and edit screen** in the design's style: RADIO SET (squelch, step, TX power, bandwidth, key beep) and DISPLAY (theme, RX view, status bar, backlight).
- **TX page:** inverted panel with power bar and time-out bar.
- **Keys:**
  - Home: digits enter a frequency (MENU enters, `*` deletes, EXIT clears). UP/DOWN tune. A/B switches VFO A/B. BAND cycles 145.500 / 223.500 / 433.500. `#` cycles power, hold `#` to lock/unlock. Side 1 is monitor, side 2 is the torch.
  - Menu: UP/DOWN move, `*`/`#` change page, 1-6 open a tile, MENU opens, EXIT goes back.
  - Lists: UP/DOWN, MENU edits (or tunes, in Weather), EXIT back. Edit: UP/DOWN change, MENU saves, EXIT cancels.
- **Unchanged from v0.1.0:** TX only on 144-146 and 430-440 MHz with valid PA calibration and a 180 s time-out; settings in a CRC-checked, wear-levelled record at NOR 0x9000 (v0.1 settings carry over); read-only PC link for `make dump-cal` / `make dump-nor`; hard write-guard on the calibration sector.

## Previewing the UI on a PC
`make preview` renders every screen into `build/preview/` using the same `firmware/src/ui/` code as the radio, with mock data from `tools/ui-preview`.

## Tools

| Command | What |
|---|---|
| `make setup` | Rust target and tools, the wrap tool, and pyserial |
| `make ping PORT=/dev/ttyUSB0` | Bootloader handshake only (radio in flash mode) |
| `make flash PORT=…` | Flash `build/marex-5rh.BF` (or `BF=<file>`) through the stock bootloader |
| `make cps-ping` / `make dump-cal` / `make dump-nor` | These talk to the CFW's programming mode: handshake, calibration dump, 2-pass full NOR dump |
| `make preview` | Render all UI screens to PNG on the PC |
| `tools/unbf.py` | Decrypt vendor .BF files |

Code origins and licenses are in `UPSTREAM.md`. The project is GPL-3.0.

## Safety
- `make flash` never touches the bootloader, so a bad build can always be re-flashed.
- Calibration lives in the NOR at 0xF000–0xFFFF. Firmware must never write it. Your verified dumps are in `dumps/` on the server.
