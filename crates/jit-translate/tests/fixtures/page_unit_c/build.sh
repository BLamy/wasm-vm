#!/usr/bin/env bash
# Rebuild work.bin (the E4-T40c2 recorded block set) in our own sway build container's riscv64
# cross gcc: tools/replay-desktop/sway/build-sway.sh creates it.
set -euo pipefail
cd "$(dirname "$0")"
export DOCKER_CONTEXT=${DOCKER_CONTEXT:-colima-replay-chromium}
C=${SWAY_BUILD_CONTAINER:-wasm-vm-sway-build}
docker start "$C" >/dev/null
docker exec "$C" mkdir -p /tmp/page_unit_c
docker cp work.c "$C:/tmp/page_unit_c/work.c"
docker cp start.S "$C:/tmp/page_unit_c/start.S"
docker exec "$C" bash -c 'cd /tmp/page_unit_c && riscv64-linux-gnu-gcc -O2 -march=rv64gc -mabi=lp64 -mcmodel=medany \
  -ffreestanding -fno-builtin -fno-pic -fno-stack-protector -nostdlib -static -Wl,-Ttext=0x80010000 \
  -Wl,--build-id=none -Wl,-e,_start -o work.elf start.S work.c && riscv64-linux-gnu-objcopy -O binary work.elf work.bin && riscv64-linux-gnu-readelf -lW work.elf | grep LOAD \
  && riscv64-linux-gnu-objdump -d work.elf | grep -c "^ "'
docker exec "$C" bash -c 'cd /tmp/page_unit_c && riscv64-linux-gnu-nm work.elf | grep " T _start" | cut -d" " -f1' > work.entry
docker cp "$C:/tmp/page_unit_c/work.bin" work.bin
ls -l work.bin
