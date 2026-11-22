#!/usr/bin/env bash
# The Linux half of a local harness release (plan 19), run in WSL by local-harness.mjs.
# Everything lives in ~/orrery-build, on WSL's own disk: both targets share one cache.
#
#   local-linux.sh setup
#   local-linux.sh build <version> <epoch> <jobs> <out-dir>
#   local-linux.sh install-test <dist-dir> <tag>
set -euo pipefail

ROOT="$HOME/orrery-build"
RUST_VERSION=1.97.0
ZIG_VERSION=0.13.0
ZIGBUILD_VERSION=0.23.4
CACHE_CAP_GB=60

export CARGO_HOME="$ROOT/cargo"
export RUSTUP_HOME="$ROOT/rustup"
export CARGO_TARGET_DIR="$ROOT/target"
export RUSTUP_TOOLCHAIN="$RUST_VERSION"
export PATH="$CARGO_HOME/bin:$ROOT/tools/zig:$PATH"

setup() {
  local missing=()
  for tool in cc file python3 qemu-aarch64-static; do
    command -v "$tool" >/dev/null 2>&1 || missing+=("$tool")
  done
  if [ "${#missing[@]}" -gt 0 ]; then
    echo "WSL is missing: ${missing[*]}. Run: wsl -d Ubuntu sudo apt-get install -y build-essential file python3 qemu-user-static" >&2
    exit 1
  fi
  mkdir -p "$ROOT"/{cargo,rustup,target,tools}
  if ! command -v rustup >/dev/null 2>&1; then
    curl -fsSL https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal --default-toolchain "$RUST_VERSION"
  fi
  rustup target add --toolchain "$RUST_VERSION" x86_64-unknown-linux-musl aarch64-unknown-linux-musl >/dev/null
  if [ "$(zig version 2>/dev/null || true)" != "$ZIG_VERSION" ]; then
    rm -rf "$ROOT/tools/zig"
    mkdir -p "$ROOT/tools/zig"
    curl -fsSL "https://ziglang.org/download/$ZIG_VERSION/zig-linux-x86_64-$ZIG_VERSION.tar.xz" | tar -xJ -C "$ROOT/tools/zig" --strip-components=1
  fi
  if [ "$(cargo zigbuild --version 2>/dev/null | awk '{print $2}')" != "$ZIGBUILD_VERSION" ]; then
    cargo install --locked cargo-zigbuild --version "$ZIGBUILD_VERSION"
  fi
  # The cache is safe to lose, and WSL's disk file never shrinks by itself.
  local used
  used=$(du -s --block-size=1G "$CARGO_TARGET_DIR" | cut -f1)
  if [ "$used" -gt "$CACHE_CAP_GB" ]; then
    echo "the build cache is ${used} GB, over the ${CACHE_CAP_GB} GB cap: starting it again"
    rm -rf "$CARGO_TARGET_DIR"
  fi
}

build() {
  local version="$1" epoch="$2" jobs="$3" out="$4"
  cd "$ROOT/src"
  export SOURCE_DATE_EPOCH="$epoch"
  export CARGO_BUILD_JOBS="$jobs"
  export CARGO_TERM_COLOR=never
  export CARGO_INCREMENTAL=0
  export CARGO_PROFILE_RELEASE_STRIP=symbols
  export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
  export RUSTFLAGS="--remap-path-prefix=$ROOT/src=/build"
  local dist="$ROOT/dist"
  rm -rf "$dist"
  mkdir -p "$dist"

  for target in x86_64-unknown-linux-musl aarch64-unknown-linux-musl; do
    echo "== $target"
    cargo xtask dev-extensions --shipped --no-install --profile release --target "$target" --zig \
      --features orrery-cli/k8s --package orrery-relay --locked
    file "$CARGO_TARGET_DIR/$target/release/orrery" | grep -q 'statically linked'
    cargo xtask package-extensions --version "$version" --target "$target" --out "$dist"
  done

  # The same for every target, so one build writes them.
  cargo xtask list-entries --version "$version" \
    --stage "$CARGO_TARGET_DIR/x86_64-unknown-linux-musl/release/extensions" > "$dist/list-entries.json"

  "$CARGO_TARGET_DIR/x86_64-unknown-linux-musl/release/orrery" --version
  "$CARGO_TARGET_DIR/x86_64-unknown-linux-musl/release/orrery-relay" --version
  qemu-aarch64-static "$CARGO_TARGET_DIR/aarch64-unknown-linux-musl/release/orrery" --version --json
  qemu-aarch64-static "$CARGO_TARGET_DIR/aarch64-unknown-linux-musl/release/orrery-relay" --version

  # Copied last: /mnt/c is slow, and a half-written folder must not look finished.
  rm -rf "$out"
  mkdir -p "$out"
  cp "$dist"/* "$out"/
}

# The real install.sh and the real archive, served locally: the manifest points at
# GitHub, so it is rewritten to the local server for the check.
install_test() {
  local dist="$1" tag="$2" work="$ROOT/install-test" server=""
  rm -rf "$work"
  mkdir -p "$work/dist" "$work/bin"
  cp "$dist"/orrery-*-x86_64-unknown-linux-musl.tar.gz "$dist/harness-latest.json" "$work/dist/"
  sed "s#https://github.com/kouji-dev/orrery-releases/releases/download/$tag#http://127.0.0.1:8765#" \
    "$work/dist/harness-latest.json" > "$work/dist/local.json"
  (cd "$work/dist" && exec python3 -m http.server 8765 >/dev/null 2>&1) &
  server=$!
  # Expanded now: `server` is a local, gone by the time the shell exits.
  trap "kill $server 2>/dev/null || true" EXIT
  sleep 1
  ORRERY_MANIFEST_URL=http://127.0.0.1:8765/local.json ORRERY_INSTALL_DIR="$work/bin" \
    ORRERY_TARGET=x86_64-unknown-linux-musl sh "$ROOT/src/landing/install.sh"
  "$work/bin/orrery" --version
}

case "${1:-}" in
  setup) setup ;;
  build) shift; build "$@" ;;
  install-test) shift; install_test "$@" ;;
  *) echo "usage: local-linux.sh setup | build <version> <epoch> <jobs> <out> | install-test <dist> <tag>" >&2; exit 2 ;;
esac
