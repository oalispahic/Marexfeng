# Flash and test Marex v0.3.0

Before you start, make sure **your NOR dumps (`cal_F000.bin`, `nor_a.bin`) are safe off the server.** This firmware never writes 0xF000–0xFFFF (the driver blocks it). It writes only its own settings record (0x9000), the channel sectors (0x0000–0x7FFF) when you store or delete a channel, and the scratch sector 0xD000.

v0.3 uses a new settings record (`MRX2`), so the Marex settings reset to defaults once. Your channels are not touched.

1. `make` must print `ROUNDTRIP_OK` (the app is about 56 of 60 KB). `make preview` renders every screen on the PC.
2. Enter flash mode, then `make ping PORT=/dev/ttyUSB0` and `make flash PORT=/dev/ttyUSB0`.
3. **Check your old channels first:** `python3 tools/channels.py dumps/nor_a.bin` lists what is stored. On the radio, press **V/M** and those channels should show as `CH 001` etc. with their names.

## Keys on Home
| Key | Action |
|---|---|
| 0-9 | VFO: type a frequency (`145500`). MR: type a 3-digit channel number |
| `*` (in entry) | delete digit; MENU applies a short entry |
| UP / DOWN | step frequency (VFO) or next/previous programmed channel (MR) |
| V/M | toggle VFO / channel mode for the active side |
| A/B | switch side A/B |
| BAND | jump 145.5 / 223.5 / 433.5 (back to VFO) |
| `#` | cycle TX power (VFO only; channels keep their own power) |
| hold `#` | keypad lock |
| `*` | start scan (VFO: whole band; MR: programmed channels) |
| Side 1 / Side 2 | monitor / torch |

## Menu (MENU key, `*`/`#` page, 1-6 open)
- **CHANNEL:** list of all stored channels. MENU on `+ Store A here` saves the active VFO (frequency, tones, shift, power, bandwidth) to the first free slot. MENU on a channel loads it. `*` twice deletes.
- **SCAN:** MENU pause/resume, UP/DOWN direction, EXIT stop. Holds 3 s on a signal; the last 3 hits are listed.
- **RADIO:** squelch, step, TX power, bandwidth, RX tone, TX tone (CTCSS + DCS), shift (+/-), offset, key beep.
- **DISPLAY:** backlight colour (the 8 design swatches: grey, green, amber, orange, blue, ice, unlit, blue negative), RX view, status bar, light time.
- **FM:** UP/DOWN 0.1 MHz, `*`/`#` seek, 1-4 presets, MENU next preset, hold 0 saves the preset. EXIT returns to the radio.
- **WEATHER:** NOAA WX1-7. **DTMF:** type digits, MENU transmits them. **TIMER:** stopwatch with laps.
- **INFO**, **DEV** (NOR hex viewer, read only), **TORCH**, **SPECTRUM** (40 bins around the active frequency, `*`/`#` span, MENU tunes to the peak).
- **COPY** still shows `NOT YET`.

## TX test (antenna or dummy load, LOW power, short press)
- Allowed only in 144–146 and 430–440 MHz and only with PA calibration. Time-out 180 s.
- Test a CTCSS tone and a repeater shift against a second radio or SDR.

If anything misbehaves, re-enter flash mode and flash the previous firmware. The bootloader is untouched.
