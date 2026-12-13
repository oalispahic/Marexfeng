# Upstream code in Marex_5RH

**Marex code** (written for this project): `firmware/src/{main.rs, app/, ui/, settings.rs, cal.rs, cps/mod.rs, fmt.rs}`, `firmware/build.rs`, `tools/bl_ping.py`, `tools/dump_nor.py`, `tools/unbf.py`, and the Makefile.

**Hardware layer, reused:** the RF/LCD/NOR drivers come from the K61 firmware [sophiel-meow/bf-k61-firmware-aura](https://github.com/sophiel-meow/bf-k61-firmware-aura) (`fd6818b` branch). We use them as already ported to the UV-5RH's MCU, pins and RF band switches by [sophiel-meow/bf-5rh-firmware-open](https://github.com/sophiel-meow/bf-5rh-firmware-open) at `e52b236`. That port is the version proven on this radio on 2026-12-13.

| Path | Origin | License |
|---|---|---|
| `firmware/src/drivers/{fd6818b,st7735,norflash}.rs` | K61 aura lineage, via the bf-5rh port | GPL-3.0 |
| `firmware/src/{board,hal}/`, `firmware/src/device/{radio,keypad,display,flashlight}.rs`, `firmware/src/cps/frame.rs` | bf-5rh port | GPL-3.0 |
| `firmware/at32f421-pac/`, `firmware/memory.x`, `firmware/.cargo/`, `firmware/rust-toolchain.toml` | bf-5rh port | Apache-2.0 (pac), GPL-3.0 |
| `tools/flash.py`, `tools/cps_proto.py` | bf-5rh port (cps_proto: settle delay, 10 handshake attempts) | GPL-3.0 |
| `tools/wrap/` | [amoxu/Baofeng-UV-5RM-5RH-RE](https://github.com/amoxu/Baofeng-UV-5RM-5RH-RE) | BSD-3-Clause |

**Local changes to the reused code:**
- `drivers/norflash.rs` refuses any write or erase overlapping **0xF000–0xFFFF** (factory calibration), and its chip-erase command was removed.
- `device/radio.rs`: `apply_pa_calibration` takes our read-only `cal::Calibration` instead of the old storage type.
- The RDA5807 FM driver and the overlay-app ABI are not included in the MVP.

The whole firmware is GPL-3.0.
