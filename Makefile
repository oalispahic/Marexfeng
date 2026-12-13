# Marex_5RH
#   make setup              one-time: Rust target/components, cargo-binutils, wrap tool, python deps
#   make                    build firmware -> build/marex-5rh.bin -> wrap -> build/marex-5rh.BF (+ roundtrip check)
#   make flash PORT=...     flash build/marex-5rh.BF via the stock bootloader (radio in flash mode!)
#   make ping PORT=...      bootloader handshake only (PING_ARGS='--dtr 0 --rts 0')
#   make cps-ping PORT=...  handshake with the running firmware's PC link
#   make dump-cal PORT=...  dump 4 KB calibration block (firmware must be running)
#   make dump-nor PORT=...  two full 2 MB NOR passes in one session + compare
PORT ?= /dev/ttyUSB0
# Use the repo-local venv when it exists (created by `make setup`), else system python3.
VENV := .venv
PY   ?= $(if $(wildcard $(VENV)/bin/python),$(VENV)/bin/python,python3)
FW   := firmware
OUT  := build
NAME := marex-5rh
WRAP := tools/wrap/uv5rm-wrap-tool
APP_MAX := 61440
BF   ?= $(OUT)/$(NAME).BF

.PHONY: preview all setup ping cps-ping flash dump-cal dump-nor clean FORCE uart-dump
all: $(OUT)/$(NAME).BF

setup: $(WRAP)
	cd $(FW) && rustup target add thumbv7em-none-eabi && rustup component add llvm-tools
	cargo install cargo-binutils
	test -x $(VENV)/bin/python || python3 -m venv $(VENV)
	$(VENV)/bin/python -m pip install -r requirements.txt

$(WRAP): tools/wrap/main.c tools/wrap/encrypt.c tools/wrap/encrypt.h
	$(MAKE) -C tools/wrap

$(OUT)/$(NAME).bin: FORCE
	@mkdir -p $(OUT)
	cd $(FW) && cargo build --release && cargo objcopy --release -- -O binary ../$(OUT)/$(NAME).bin
	@$(PY) -c "import os,sys; n=os.path.getsize('$@'); print(f'app size: {n} / $(APP_MAX) bytes'); sys.exit(n > $(APP_MAX))" \
	  || (echo 'ERROR: app image exceeds 60 KB application area'; exit 1)

$(OUT)/$(NAME).BF: $(OUT)/$(NAME).bin $(WRAP)
	$(WRAP) -m wrap -i $< -o $@ -f
	@mkdir -p $(OUT)/check
	$(PY) tools/unbf.py $(OUT)/check $@
	@cmp $(OUT)/check/$(NAME).BF.r1.bin $< && echo 'ROUNDTRIP_OK: .BF decrypts back to the built binary'

ping:
	$(PY) tools/bl_ping.py $(PORT) $(PING_ARGS)

cps-ping:
	$(PY) tools/bl_ping.py $(PORT) --cps --wait 3 $(PING_ARGS)

flash: $(BF)
	@echo "Radio must be in flash mode (hold side key + power on). Do not press PTT."
	$(PY) tools/flash.py $(BF) $(PORT)

dump-cal:
	@mkdir -p dumps
	$(PY) tools/dump_nor.py tools $(PORT) dumps/cal_F000.bin --start 0xF000 --len 0x1000

# Receive DEV TOOLS > UART dump (start this, then select it on the radio).
UART_BAUD ?= 115200
uart-dump:
	@mkdir -p dumps
	$(PY) tools/uart_dump.py $(PORT) dumps/uart_dump.bin --baud $(UART_BAUD)

dump-nor:
	@mkdir -p dumps
	$(PY) tools/dump_nor.py tools $(PORT) dumps/nor_a.bin dumps/nor_b.bin

# Render every UI screen to PNG on the PC (same ui/ code as the radio).
preview:
	cd tools/ui-preview && cargo run -q --release -- ../../build/preview
	$(PY) -c "import glob,PIL.Image as I; [I.open(f).save(f[:-4]+'.png') for f in glob.glob('build/preview/*.ppm')]" 2>/dev/null || echo "PPM files in build/preview (pip install pillow for PNG)"

clean:
	rm -rf $(OUT)
	$(MAKE) -C tools/wrap clean
	cd $(FW) && cargo clean
