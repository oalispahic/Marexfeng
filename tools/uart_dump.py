#!/usr/bin/env python3
"""Receive a DEV TOOLS > UART dump from the radio.

Start this first, then on the radio pick MENU > DEV > Dump area, set the same
Baud rate, and select "UART dump". Frame: b"MRXD" + addr u32 LE + len u32 LE,
then the raw bytes, then CRC16-XMODEM (LE) of the data.

usage: uart_dump.py <port> <out.bin> [--baud 115200]
"""
import sys, time, argparse, hashlib
import serial


def crc16(data):
    crc = 0
    for b in data:
        crc ^= b << 8
        for _ in range(8):
            crc = ((crc << 1) ^ 0x1021) if crc & 0x8000 else crc << 1
        crc &= 0xFFFF
    return crc


ap = argparse.ArgumentParser()
ap.add_argument("port")
ap.add_argument("out")
ap.add_argument("--baud", type=int, default=115200)
a = ap.parse_args()

s = serial.Serial(a.port, a.baud, timeout=0.5)
s.dtr = False
s.rts = False
print(f"waiting on {a.port} @ {a.baud} ... select UART dump on the radio")
win = b""
while not win.endswith(b"MRXD"):
    c = s.read(1)
    if c:
        win = (win + c)[-4:]
hdr = s.read(8)
addr = int.from_bytes(hdr[:4], "little")
length = int.from_bytes(hdr[4:], "little")
print(f"dump 0x{addr:06X} + 0x{length:X}")
buf = bytearray()
t0 = time.time()
idle = 0
while len(buf) < length + 2:
    chunk = s.read(min(4096, length + 2 - len(buf)))
    if not chunk:
        idle += 1
        if idle > 10:
            sys.exit(f"\ntimeout after {len(buf)} bytes")
        continue
    idle = 0
    buf += chunk
    pct = 100 * len(buf) // (length + 2)
    print(f"\r{pct:3d}%  {len(buf)}/{length + 2}  {time.time() - t0:5.0f}s", end="", flush=True)
print()
data, crc = bytes(buf[:length]), int.from_bytes(buf[length:], "little")
ok = crc16(data) == crc
open(a.out, "wb").write(data)
print(f"wrote {len(data)} bytes to {a.out}  sha256={hashlib.sha256(data).hexdigest()}  CRC {'OK' if ok else 'BAD'}")
sys.exit(0 if ok else 1)
