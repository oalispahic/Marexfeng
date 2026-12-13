#!/usr/bin/env python3
"""Read-only dump of the UV-5RH's 2 MB SPI NOR over the K-cable.

Needs the radio to be running bf5rh-fw (firmware/). It only sends
CMD_READ_FLASH_RAW (0x44): 64 bytes per frame, wire addr = offset / 64,
then CMD_END (radio reboots). Nothing is written to the NOR.

usage: dump_nor.py <firmware/tools dir> <port> <out.bin> [<out2.bin> ...]
          [--start 0xF000] [--len 0x1000]
Several outputs = several independent read passes in ONE programming session;
the script reports whether all passes are identical.
"""
import argparse, hashlib, sys, time

ap = argparse.ArgumentParser()
ap.add_argument("tools_dir", help="dir containing cps_proto.py (tools/)")
ap.add_argument("port")
ap.add_argument("out", nargs="+")
ap.add_argument("--start", type=lambda s: int(s, 0), default=0)
ap.add_argument("--len", type=lambda s: int(s, 0), default=0x200000)
a = ap.parse_args()
sys.path.insert(0, a.tools_dir)
from cps_proto import CpsSession, CpsError, CMD_READ_FLASH_RAW  # noqa: E402

CHUNK = 64
assert a.start % CHUNK == 0 and a.len % CHUNK == 0 and a.start + a.len <= 0x200000


def open_session():
    try:
        return CpsSession(a.port, reboot=True)
    except CpsError:
        # A previous run may have left the radio inside a programming session
        # (it ignores handshakes there and only resets after 2 s of silence).
        print("no ACK; waiting for the radio to leave a stale session / reboot ...")
        time.sleep(6)
        return CpsSession(a.port, reboot=True)


def read_pass(s, label):
    out = bytearray()
    t0 = time.monotonic()
    for off in range(a.start, a.start + a.len, CHUNK):
        cmd, addr, data = s.send(CMD_READ_FLASH_RAW, off // CHUNK)
        if cmd != CMD_READ_FLASH_RAW or addr != off // CHUNK or len(data) != CHUNK:
            sys.exit(f"bad reply at 0x{off:06X}: cmd=0x{cmd:02X} addr=0x{addr:04X} len={len(data)}")
        out += data
        if (off // CHUNK) % 256 == 0:
            done = off - a.start + CHUNK
            print(f"\r{label} 0x{off:06X} {100*done//a.len:3d}% {time.monotonic()-t0:5.0f}s", end="", flush=True)
    print()
    return bytes(out)


hashes = []
with open_session() as s:
    for i, path in enumerate(a.out):
        data = read_pass(s, f"pass {i+1}/{len(a.out)}")
        open(path, "wb").write(data)
        h = hashlib.sha256(data).hexdigest()
        hashes.append(h)
        print(f"wrote {len(data)} bytes to {path}  sha256={h}")
# leaving the with-block sends CMD_END -> radio reboots

if len(hashes) > 1:
    if len(set(hashes)) == 1:
        print("DUMPS MATCH")
    else:
        print("DUMPS DIFFER - do not trust them, re-dump")
        sys.exit(1)
