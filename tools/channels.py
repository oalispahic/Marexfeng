#!/usr/bin/env python3
"""List the channels stored in a NOR dump (stock layout, 32 B x 1000 at 0x0000).

usage: tools/channels.py dumps/nor_a.bin
"""
import sys

CTCSS_MIN = 250


def bcd(b):
    h, l = b >> 4, b & 15
    if h > 9 or l > 9:
        return None
    return h * 10 + l


def hz(b):
    d = [bcd(x) for x in b]
    if None in d:
        return None
    return (d[3] * 1_000_000 + d[2] * 10_000 + d[1] * 100 + d[0]) * 10


def tone(v):
    if v > CTCSS_MIN:
        return f"{v / 10:.1f}"
    if 1 <= v <= 105:
        return f"DCS#{v}N"
    if 106 <= v <= 210:
        return f"DCS#{v - 105}I"
    return "-"


data = open(sys.argv[1], "rb").read()
n = 0
for slot in range(1000):
    r = data[slot * 32:(slot + 1) * 32]
    rx = hz(r[0:4])
    if rx is None or not 18e6 <= rx <= 1e9:
        continue
    tx = hz(r[4:8]) or rx
    name = r[20:32].split(b"\0")[0].split(b"\xff")[0].decode("ascii", "replace").strip()
    pw = ["HIGH", "MID", "LOW"][min(r[14], 2)]
    bw = "N" if r[15] & 0x40 else "W"
    print(f"CH {slot:03d}  {name:12s} RX {rx / 1e6:9.5f}  TX {tx / 1e6:9.5f}  "
          f"rx {tone(int.from_bytes(r[8:10], 'little')):8s} tx {tone(int.from_bytes(r[10:12], 'little')):8s} {pw:4s} {bw}")
    n += 1
print(f"{n} channels")
