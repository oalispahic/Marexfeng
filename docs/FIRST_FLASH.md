# First flash of Marex MVP: test checklist

Before you start, make sure **your NOR dumps (`cal_F000.bin`, `nor_a.bin`) are safe off the server.** This firmware never writes 0xF000–0xFFFF (the driver blocks it), but it does write its own settings record at 0x9000.

1. Run `make` and check that it prints `ROUNDTRIP_OK` (the app is about 24 KB).
2. Enter flash mode, then run `make ping PORT=/dev/ttyUSB0` followed by `make flash PORT=/dev/ttyUSB0`.
3. **Boot screen:** `MAREX 5RH`, then the version, then `RF 4829 OK` and `Calibration OK`.
   - If it shows `??` or `NO CALIBRATION`, stop and report it. TX is refused without calibration anyway.
4. **Home screen:** status bar (power L/M/H, N/W, voltage), frequency `145.50000`, RSSI bar, key-hint footer.
5. **Receive:** use a busy frequency or a second radio on low power. The RSSI bar moves, `RX` appears in the status bar, and audio plays.
   - **Side key 1** (MONI) forces audio open.
   - **Squelch** 0–9 is in the menu.
6. **Keys:**
   - Digits enter a frequency: `145500` tunes to 145.500. `*` deletes a digit, MENU applies a shorter entry.
   - **UP/DOWN** steps the frequency by the step size.
   - `*` cycles the TX power, `A/B` toggles narrow/wide, and side key 2 toggles the flashlight.
   - Hold `#` to lock the keypad, and hold it again to unlock.
7. **Menu** (MENU key): Squelch, Step, TX power, Bandwidth, Status bar (Voltage/Uptime), RX display (RSSI bar / Full screen), Backlight, Key beep, Weather (NOAA), Spectrum (placeholder), About. Settings are saved 3 s after a change.
8. **TX test: antenna or dummy load attached, LOW power, short press.**
   - Allowed only in 144–146 and 430–440 MHz, and only when the PA calibration entry exists. Anywhere else it shows `TX: out of band`.
   - The time-out timer is 180 s.
   - Check on a second radio or an SDR that the carrier is on frequency.
9. **PC link:** with the radio on, `make cps-ping` should show the ACK and the screen should show "PC LINK". `make dump-cal` should give the **same sha256** as your earlier `cal_F000.bin`.

If anything misbehaves, re-enter flash mode and flash the previous firmware (UV5RH_CFW `make flash`). The bootloader is untouched, so you can always go back.
