#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
target=$root/target/ship
platform=${1:-linux}
llvm=$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin
case "$platform" in
  linux) builder=zigbuild; triple=(--target x86_64-unknown-linux-gnu.2.17); binary=$target/x86_64-unknown-linux-gnu/dist/calcite-server; binutils=""; extension=""; name=linux-x86_64; march=x86_64_v2; cflags=CFLAGS_x86_64_unknown_linux_gnu ;;
  linux-arm64) builder=zigbuild; triple=(--target aarch64-unknown-linux-gnu.2.17); binary=$target/aarch64-unknown-linux-gnu/dist/calcite-server; binutils=$llvm/llvm-; extension=""; name=linux-aarch64; march=""; cflags="" ;;
  windows) builder=build; triple=(--target x86_64-pc-windows-gnu); binary=$target/x86_64-pc-windows-gnu/dist/calcite-server.exe; binutils=x86_64-w64-mingw32-; extension=.exe; name=windows-x86_64; march=x86-64-v2; cflags=CFLAGS_x86_64_pc_windows_gnu ;;
  *) echo "usage: tools/dist.sh [linux|linux-arm64|windows]" >&2; exit 2 ;;
esac
build=$(date -u +%Y%m%d-%H%M%S)-$name
symbols=$root/symbols/calcite-server-$build.debug
shipped=$target/calcite-server-$name$extension
stats=https://calcite.commonpowered.com/api
bolt=${CALCITE_BOLT:-$HOME/tools/bolt/usr/lib/llvm-19/bin}
if [[ $platform == linux && ! -x $bolt/llvm-bolt ]]; then
  echo "BOLT is missing from $bolt: run apt-get download bolt-19 libbolt-19-dev and dpkg -x both into ~/tools/bolt, or set CALCITE_BOLT" >&2
  exit 2
fi
if [[ $platform == linux ]] && (( $(cat /proc/sys/kernel/perf_event_paranoid) > 1 )); then
  echo "perf can't record the branches BOLT needs: put kernel.perf_event_paranoid = 1 in /etc/sysctl.d/99-calcite.conf and run sudo sysctl --system" >&2
  exit 2
fi
home=$HOME
here=$root
if [[ $OSTYPE == msys || $OSTYPE == cygwin ]]; then
  if [[ $platform != windows ]]; then
    echo "only the windows build runs on Windows" >&2
    exit 2
  fi
  mingw=${CALCITE_MINGW:-$HOME/tools/mingw-win32/mingw64/bin}
  if [[ $("$mingw/gcc" -v 2>&1) != *"Thread model: win32"* ]]; then
    echo "$mingw must hold a MinGW-w64 with win32 threads (niXman's MinGW-Builds), or set CALCITE_MINGW" >&2
    exit 2
  fi
  export PATH="$mingw:$PATH"
  export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-1.99.1-x86_64-pc-windows-gnu}
  binutils=""
  home=$(cygpath -w "$HOME")
  here=$(cygpath -w "$root")
fi

export RUSTFLAGS="--remap-path-prefix=$home=~ --remap-path-prefix=$here=."
export CALCITE_BUILD=$build
export CALCITE_STATS_URL=$stats
export CARGO_PROFILE_DIST_DEBUG=line-tables-only
export CARGO_PROFILE_DIST_STRIP=none
export CARGO_PROFILE_DIST_LTO=fat
export CARGO_PROFILE_DIST_CODEGEN_UNITS=1
cd "$root"
ulimit -n "$(ulimit -Hn)"
if [[ -n $march ]]; then
  export RUSTFLAGS="$RUSTFLAGS -Ctarget-cpu=x86-64-v2"
  export TARGET_CPU=$march
  export "$cflags=-march=$march"
fi
if [[ $platform == linux ]]; then
  export CFLAGS_x86_64_unknown_linux_gnu="$CFLAGS_x86_64_unknown_linux_gnu -DLIBDEFLATE_ASSEMBLER_DOES_NOT_SUPPORT_AVX512VNNI -DLIBDEFLATE_ASSEMBLER_DOES_NOT_SUPPORT_VPCLMULQDQ"
fi
if [[ $platform == linux ]]; then
  profiles=$target/pgo
  rm -rf "$profiles"
  RUSTFLAGS="$RUSTFLAGS -Cprofile-generate=$profiles/raw -Clinker=$root/tools/pgo-link.sh" cargo "$builder" --profile dist -p calcite-server --features gui --target-dir "$target/pgo-build" "${triple[@]}"
  BENCH_BIN=$target/pgo-build/x86_64-unknown-linux-gnu/dist/calcite-server bash "$root/tools/pgo-train.sh"
  "$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-profdata" merge -o "$profiles/calcite.profdata" "$profiles/raw"
  export RUSTFLAGS="$RUSTFLAGS -Cprofile-use=$profiles/calcite.profdata -Clinker=$root/tools/relocs-link.sh"
fi
cargo "$builder" --profile dist -p calcite-server --features gui --target-dir "$target" "${triple[@]}"
if [[ $platform == linux ]]; then
  BENCH_BIN=$binary perf record -e cycles:u -j any,u -F 999 -o "$profiles/bolt.perf" -- bash "$root/tools/pgo-train.sh" > /dev/null 2>&1
  "$bolt/perf2bolt" -p "$profiles/bolt.perf" -o "$profiles/bolt.fdata" "$binary" > /dev/null
  rm "$profiles/bolt.perf"
  "$bolt/llvm-bolt" "$binary" -o "$binary.bolt" -data="$profiles/bolt.fdata" -reorder-blocks=ext-tsp -reorder-functions=cdsort -split-functions -split-all-cold -split-eh -icf=1 -use-gnu-stack -update-debug-sections > /dev/null
  mv "$binary.bolt" "$binary"
fi

if [[ -n $march ]]; then
  bash "$root/tools/check-x86-64-v2.sh" "$binary" "${binutils}objdump"
fi

mkdir -p "$root/symbols"
"${binutils}objcopy" --only-keep-debug "$binary" "$symbols"
"${binutils}objcopy" --strip-all --remove-section=.note.bolt_info "$binary"
cp "$binary" "$shipped"

leaks=$(strings "$binary" | grep -c -F "$home" || true)
names=$("${binutils}nm" "$binary" 2>/dev/null | wc -l)
echo "$shipped, build $build"
echo "size $(stat -c %s "$binary") bytes"
if [[ $platform == linux* ]]; then
  echo "needs $("${binutils}objdump" -T "$binary" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1)"
fi
echo "sha256 $(sha256sum "$binary" | cut -d' ' -f1)"
echo "symbols kept privately in $symbols"
echo "$names symbols, $leaks strings with $home"
if [[ $OSTYPE != msys && $OSTYPE != cygwin && -f $root/tools/licenses.sh ]] && ! bash "$root/tools/licenses.sh" 2>/dev/null | cmp -s - "$root/licenses.json"; then
  echo "licenses.json is out of date, so run tools/licenses.sh > licenses.json, commit it, and run the website's tools/licenses.py" >&2
  exit 1
fi
if (( leaks > 0 || names > 0 )); then
  echo "the binary still carries symbols or local paths" >&2
  exit 1
fi
