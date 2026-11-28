#!/usr/bin/env bash
# E5-T46: sway 1.9 for riscv64 with sway-1.9-render-opaque.patch, cross-built against Ubuntu 24.04's own
# riscv64 libraries (wlroots 0.17 etc.), for the Replay desktop image (installed as /usr/local/bin/sway,
# pinned by sha256 in tools/build-replay-desktop-image.sh).
#
# Why: sway 1.9 renders with its own desktop/render.c, which fills every damaged region and composites
# every surface with OVER. On the desktop that was most of a click (E4-T40c1, E5-T46: about 4 M filled and
# 2.4 M blended pixels per click). The patch copies a fully opaque surface at full alpha (pixman SRC) and
# leaves the background unfilled under visible, fully opaque views that lie inside their content box.
#
# Runs on the colima VM (arm64) in a throwaway container; the riscv64 dev packages are unpacked into a
# sysroot (apt cannot configure riscv64 python on an arm64 host).
#   bash tools/replay-desktop/sway/build-sway.sh   →  local/sway-1.9-opaque/sway
set -euo pipefail
cd "$(dirname "$0")/../../.."
export DOCKER_CONTEXT=${DOCKER_CONTEXT:-colima-replay-chromium}
C=${SWAY_BUILD_CONTAINER:-wasm-vm-sway-build}
docker create --name "$C" ubuntu:24.04 sleep infinity >/dev/null 2>&1 || true
docker start "$C" >/dev/null
docker cp tools/replay-desktop/sway/sway-1.9-render-opaque.patch "$C:/tmp/sway-1.9-render-opaque.patch"
docker exec "$C" bash -c '
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
dpkg --add-architecture riscv64
sed -i "s#^URIs: .*#URIs: http://ports.ubuntu.com/ubuntu-ports/#; s#^Types: deb\$#Types: deb deb-src#" /etc/apt/sources.list.d/ubuntu.sources
apt-get update -qq >/dev/null
apt-get install -y -qq --no-install-recommends gcc-riscv64-linux-gnu g++-riscv64-linux-gnu meson ninja-build \
  pkg-config dpkg-dev wayland-protocols libwayland-bin python3 libglib2.0-dev-bin >/dev/null
DEV="libwlroots-dev libjson-c-dev libpcre2-dev libpango1.0-dev libcairo2-dev libgdk-pixbuf-2.0-dev libevdev-dev
  libinput-dev libxkbcommon-dev libwayland-dev libdrm-dev libpixman-1-dev libsystemd-dev libc6-dev"
mkdir -p /debs /sysroot /sysroot-aside && cd /debs
plan=$(apt-get install -s --no-install-recommends $(for p in $DEV; do echo $p:riscv64; done) 2>/dev/null \
  | awk "/^Inst /{print \$2}" | grep -v "^python\|^libpython")
apt-get download $(echo "$plan" | sed "s/:riscv64\$/:riscv64/") >/dev/null 2>&1 || true
for d in *.deb; do dpkg -x "$d" /sysroot; done
cp -r /usr/share/wayland-protocols /sysroot/usr/share/ && cp /usr/share/pkgconfig/wayland-protocols.pc /sysroot/usr/share/pkgconfig/
mkdir -p /sysroot/usr/bin && ln -sf /usr/bin/wayland-scanner /sysroot/usr/bin/wayland-scanner
# The sysroot libc linker scripts would shadow the cross toolchain libc.
cd /sysroot/usr/lib/riscv64-linux-gnu && for f in libc.so libm.so libmvec.so libpthread.so libdl.so librt.so libc.a libm.a libc_nonshared.a libpthread.a libdl.a crt1.o crti.o crtn.o Scrt1.o; do [ -e $f ] && mv $f /sysroot-aside/ || true; done
cat > /opt/rv64.cross <<EOF
[binaries]
c = '"'"'riscv64-linux-gnu-gcc'"'"'
cpp = '"'"'riscv64-linux-gnu-g++'"'"'
ar = '"'"'riscv64-linux-gnu-ar'"'"'
strip = '"'"'riscv64-linux-gnu-strip'"'"'
pkg-config = '"'"'pkg-config'"'"'
[properties]
sys_root = '"'"'/sysroot'"'"'
pkg_config_libdir = ['"'"'/sysroot/usr/lib/riscv64-linux-gnu/pkgconfig'"'"', '"'"'/sysroot/usr/share/pkgconfig'"'"']
[built-in options]
c_args = ['"'"'-I/sysroot/usr/include'"'"', '"'"'-I/sysroot/usr/include/riscv64-linux-gnu'"'"']
c_link_args = ['"'"'-L/sysroot/usr/lib/riscv64-linux-gnu'"'"', '"'"'-Wl,-rpath-link,/sysroot/usr/lib/riscv64-linux-gnu'"'"', '"'"'-Wl,-rpath-link,/sysroot/lib/riscv64-linux-gnu'"'"']
[host_machine]
system = '"'"'linux'"'"'
cpu_family = '"'"'riscv64'"'"'
cpu = '"'"'riscv64'"'"'
endian = '"'"'little'"'"'
EOF
cd /opt && apt-get source -qq sway >/dev/null 2>&1
cd /opt/sway-1.9 && patch -p1 --forward < /tmp/sway-1.9-render-opaque.patch
export PKG_CONFIG_SYSROOT_DIR=/sysroot
meson setup build --cross-file /opt/rv64.cross -Dbuildtype=release -Dman-pages=disabled -Dxwayland=disabled \
  -Dtray=disabled -Dswaybar=false -Dswaynag=false -Dgdk-pixbuf=disabled -Ddefault-wallpaper=false \
  -Dfish-completions=false -Dzsh-completions=false -Dbash-completions=false >/dev/null
ninja -C build sway/sway >/dev/null
riscv64-linux-gnu-strip -o /tmp/sway.stripped build/sway/sway'
mkdir -p local/sway-1.9-opaque
docker cp "$C:/tmp/sway.stripped" local/sway-1.9-opaque/sway
shasum -a 256 local/sway-1.9-opaque/sway
