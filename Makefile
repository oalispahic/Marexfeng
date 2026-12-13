# Marex_5RH: tools-only Makefile (firmware target is added once the firmware base is in).
#   make setup | make ping | make cps-ping | make flash BF=... | make dump-cal | make dump-nor   (PORT=/dev/ttyUSB0)
PORT ?= /dev/ttyUSB0
PY   ?= python3
WRAP := tools/wrap/uv5rm-wrap-tool
BF   ?= build/marex-5rh.BF

.PHONY: setup wrap-tool ping cps-ping flash dump-cal dump-nor
setup: wrap-tool
	$(PY) -m pip install -r requirements.txt
wrap-tool: $(WRAP)
$(WRAP): tools/wrap/main.c tools/wrap/encrypt.c tools/wrap/encrypt.h
	$(MAKE) -C tools/wrap
ping:
	$(PY) tools/bl_ping.py $(PORT) $(PING_ARGS)
cps-ping:
	$(PY) tools/bl_ping.py $(PORT) --cps --wait 3 $(PING_ARGS)
flash:
	@echo "Radio must be in flash mode (hold side key + power on). Do not press PTT."
	$(PY) tools/flash.py $(BF) $(PORT)
dump-cal:
	@mkdir -p dumps
	$(PY) tools/dump_nor.py tools $(PORT) dumps/cal_F000.bin --start 0xF000 --len 0x1000
dump-nor:
	@mkdir -p dumps
	$(PY) tools/dump_nor.py tools $(PORT) dumps/nor_a.bin dumps/nor_b.bin
