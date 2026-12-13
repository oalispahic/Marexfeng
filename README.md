# Marex_5RH

Custom firmware for the Baofeng UV-5RH, NRF variant (AT32F421 MCU, FD6818B RF chip). It's written in Rust.

**Status:** the repo skeleton and the radio tools are in. The firmware base is still pending a decision.

## MVP scope (agreed 2026-12-13)
- **UI:** monochrome design first. The "modern" design comes in a later version.
- **Language:** English only.
- **Receive display:** configurable in Settings. The default is an RSSI bar on Home, and full-screen receive is the alternative.
- **Menu:** scrollable, and includes both Weather (NOAA) and Spectrum.
- **Status bar:** shows battery voltage or uptime, configurable in Settings. There's no clock, because the radio has no RTC.
- Everything else in the design comes after the MVP, except quick wins, which we'll agree on separately.

## Tools (work today)

| Command | What |
|---|---|
| `make setup` | Build the wrap tool and install pyserial |
| `make ping PORT=/dev/ttyUSB0` | Bootloader handshake only (radio in flash mode) |
| `make flash BF=<file.BF> PORT=…` | Flash a .BF through the stock bootloader |
| `make cps-ping` / `make dump-cal` / `make dump-nor` | These talk to the CFW's programming mode: handshake, calibration dump, 2-pass full NOR dump |
| `tools/unbf.py` | Decrypt vendor .BF files |

The tool sources are `tools/flash.py` and `tools/cps_proto.py` (from sophiel, GPL-3.0), and `tools/wrap/` (amoxu, BSD-3). Our own are `bl_ping.py`, `dump_nor.py` and `unbf.py`.

## Safety
- `make flash` never touches the bootloader, so a bad build can always be re-flashed.
- Calibration lives in the NOR at 0xF000–0xFFFF. Firmware must never write it. Your verified dumps are in `dumps/` on the server.
