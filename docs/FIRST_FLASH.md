# First flash of Marex MVP: test checklist

Before you start, make sure **your NOR dumps (`cal_F000.bin`, `nor_a.bin`) are safe off the server.** This firmware never writes 0xF000–0xFFFF (the driver blocks it), but it does write its own settings record at 0x9000.

1. Run `make` and check that it prints `ROUNDTRIP_OK` (the app is about 38 KB). `make preview` shows every screen on the PC first, so you know what to expect.
2. Enter flash mode, then run `make ping PORT=/dev/ttyUSB0` followed by `make flash PORT=/dev/ttyUSB0`.
3. **Boot screen:** `M A R E X`, big `UV-5RH`, the version, then `RF 4829 OK  CAL OK`.
   - If it shows `??` or `NO CAL`, stop and report it. TX is refused without calibration anyway.
4. **Home screen:** light grey background like the design. Status bar (signal bars, power tag, battery, voltage), VFO A box `145.500 00` and VFO B box `433.500 00`, softkeys MENU / TUNE.
   - **Check the colours:** the background should be light grey and the text near-black. If they look swapped (dark or bluish-orange), tell me: the panel may use BGR order.
5. **Receive:** use a busy frequency or a second radio on low power. The S-meter appears at the bottom of the A box, the signal bars fill, and audio plays.
   - **Side key 1** (MONI) forces audio open.
   - **Squelch** 0–9 is in the menu.
6. **Keys:**
   - Digits enter a frequency: `145500` tunes to 145.500. `*` deletes a digit, MENU applies a shorter entry.
   - **UP/DOWN** steps the frequency by the step size.
   - `#` cycles the TX power, `A/B` switches VFO A/B, BAND jumps 145.5 / 223.5 / 433.5, and side key 2 toggles the torch.
   - Hold `#` to lock the keypad, and hold it again to unlock.
7. **Menu** (MENU key): 3x2 icon tiles over 3 pages (`*`/`#` change page, 1-6 open a tile).
   - RADIO: squelch, step, TX power, bandwidth, key beep. DISPLAY: theme, RX view (BAR/FULL), status bar (VOLT/UPTIME), backlight.
   - DISPLAY > Theme previews each colour live; MENU saves, EXIT cancels.
   - WEATHER tunes NOAA WX1-7; INFO shows firmware, RF chip, calibration, battery, uptime; TORCH toggles the torch.
   - The other tiles show `NOT YET`. Settings are saved 3 s after a change.
8. **TX test: antenna or dummy load attached, LOW power, short press.**
   - Allowed only in 144–146 and 430–440 MHz, and only when the PA calibration entry exists. Anywhere else it shows `TX: OUT OF BAND`.
   - The time-out timer is 180 s.
   - Check on a second radio or an SDR that the carrier is on frequency.
9. **PC link:** with the radio on, `make cps-ping` should show the ACK and the screen should show "PC LINK". `make dump-cal` should give the **same sha256** as your earlier `cal_F000.bin`.

If anything misbehaves, re-enter flash mode and flash the previous firmware (UV5RH_CFW `make flash`). The bootloader is untouched, so you can always go back.
