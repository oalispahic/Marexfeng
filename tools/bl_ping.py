#!/usr/bin/env python3
"""Bootloader handshake check only (no erase/write). Prints every raw byte received.

usage: bl_ping.py <port> [--dtr 0|1] [--rts 0|1] [--wait 2] [--cps]
--cps: instead send the CFW programming handshake "PROGRAMBF-5RH" (radio running bf5rh-fw); expect 06
Expected reply in flash mode: AA 01 06 00 00 C4 14 EF
"""
import argparse, time
import serial

def crc16_xmodem(data):
    crc = 0
    for b in data:
        crc ^= b << 8
        for _ in range(8):
            crc = ((crc << 1) ^ 0x1021) if crc & 0x8000 else crc << 1
        crc &= 0xFFFF
    return crc

ap = argparse.ArgumentParser()
ap.add_argument("port")
ap.add_argument("--dtr", type=int, choices=[0, 1], default=None)
ap.add_argument("--rts", type=int, choices=[0, 1], default=None)
ap.add_argument("--wait", type=float, default=2.0)
ap.add_argument("--cps", action="store_true")
a = ap.parse_args()

body = bytes([0x01, 0x00, 0x00, 10]) + b"BOOTLOADER"
frame = b"\xAA" + body + crc16_xmodem(body).to_bytes(2, "big") + b"\xEF"
if a.cps:
    frame = b"PROGRAMBF-5RH"
p = serial.Serial(a.port, 115200, 8, "N", 1, timeout=0.05)
if a.dtr is not None:
    p.dtr = bool(a.dtr)
if a.rts is not None:
    p.rts = bool(a.rts)
print(f"port={a.port} dtr={p.dtr} rts={p.rts}")
time.sleep(0.1)
p.reset_input_buffer()
print("TX:", frame.hex(" ").upper())
p.write(frame)
rx = bytearray()
end = time.monotonic() + a.wait
while time.monotonic() < end:
    rx += p.read(64)
print("RX:", rx.hex(" ").upper() if rx else "(nothing)")
if a.cps and rx[:1] == b"\x06":
    print("OK: CFW CPS ACK (radio now in programming mode; it resets after 2 s idle)")
elif a.cps and frame in bytes(rx):
    print("NOTE: our TX echoed back on RX (half-duplex cable?)")
if rx.startswith(bytes.fromhex("AA 01 06")):
    print("OK: bootloader ACK")
p.close()
