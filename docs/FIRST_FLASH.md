# Flash and test Marex v0.3.2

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
| BAND | jump 118.0 (air, AM) / 145.5 / 223.5 / 433.5 (back to VFO) |
| `#` | cycle TX power (in channel mode it changes and saves that channel's power) |
| hold `#` | keypad lock |
| `*` | start scan (VFO: whole band; MR: programmed channels) |
| Side 1 / Side 2 | monitor / torch |

## Menu (MENU key, `*`/`#` page, 1-6 open)
- **CHANNEL:** list of all stored channels. MENU on `+ Store A here` saves the active VFO (frequency, tones, shift, power, bandwidth) to the first free slot. MENU on a channel loads it. `*` twice deletes.
- **SCAN:** MENU pause/resume, UP/DOWN direction, EXIT stop. Holds 3 s on a signal; the last 3 hits are listed.
- **RADIO:** squelch, step, TX power, bandwidth, RX tone, TX tone (CTCSS + DCS), shift (+/-), offset, TX band, key beep.
- **RX:** 18-560 and 740-1000 MHz. 108-137 MHz is airband: AM receive, no TX.
- **DISPLAY:** backlight colour (the 8 design swatches: grey, green, amber, orange, blue, ice, unlit, blue negative), RX view, status bar, light time.
- **FM:** UP/DOWN 0.1 MHz, `*`/`#` seek, 1-4 presets, MENU next preset, hold 0 saves the preset. EXIT returns to the radio.
- **WEATHER:** NOAA WX1-7. **DTMF:** type digits, MENU transmits them. **TIMER:** stopwatch with laps.
- **INFO**, **DEV** (see DEV TOOLS below), **TORCH**, **SPECTRUM** (40 bins around the active frequency, `*`/`#` span, MENU tunes to the peak).
- **COPY** still shows `NOT YET`.

## Settings persistence (fixed in v0.3.1)
Settings are saved right away when you confirm an edit with MENU (other changes 3 s later, and on power-off). If the settings sector holds an older record, it is erased and rewritten, then read back to verify. Test: change the backlight colour, power off, power on.

## DEV TOOLS (MENU > DEV)
| Row | What |
|---|---|
| NOR viewer | hex view of the 2 MB flash, read only |
| Dump area | CAL 4K, SETTINGS, CHANNELS, VFO+DTMF, FULL 2MB |
| UART dump | streams the area over the K-cable. Start `make uart-dump PORT=/dev/ttyUSB0 UART_BAUD=115200` on the PC **first**, then press MENU here. EXIT stops |
| UART monitor | shows incoming bytes (ASCII + hex), MENU clears. PTT is ignored while it is open |
| Baud rate | 9600 to 460800 for dump and monitor. Back to 115200 when you leave DEV, so the PC link keeps working |
| RF registers | FD6818B register reads, UP/DOWN and `*`/`#` move, MENU re-reads |
| Last key | key tester: name + P(ress)/S(ingle)/L(ong)/R(epeat) |
| Reset settings | MENU twice: erases only the Marex settings sector 0x9000 and reboots. Channels and calibration are untouched |
| Battery ADC | raw reading |
| Reboot | saves and restarts |

## TX test (antenna or dummy load, LOW power, short press)
- Allowed only inside the RADIO > TX band setting (default CE HAM: 144–146, 430–440 MHz) and only where PA calibration exists. Never in airband. Time-out 180 s.
- Test a CTCSS tone and a repeater shift against a second radio or SDR.

If anything misbehaves, re-enter flash mode and flash the previous firmware. The bootloader is untouched.
