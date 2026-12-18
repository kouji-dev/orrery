#!/usr/bin/env bash
# The desktop app's Mac build, the one body every hosted Mac runs (codemagic.yaml `desktop-mac`, bitrise.yml,
# .circleci/config.yml): check the tag, set up Rust, package, and copy the .dmg and the update archive into <out-dir>.
#
#   bash scripts/release/mac-ci.sh <tag> <out-dir> [--sign]
#
# <tag> may be empty (a build of a branch: nothing is checked against it). --sign signs the update archive
# (desktop-package.mjs --sign, TAURI_SIGNING_PRIVATE_KEY in the environment) and copies its .sig too; only Codemagic
# holds the key. What stays in each config: where the tag comes from, the out-dir its artifacts are kept from, and
# Codemagic's upload into the draft.
#
# Limits: Apple silicon only; run from the repository root; Xcode 26.x only (Xcode 27's linker leaves a proc-macro
# rustc 1.97 cannot read); nothing is cached here, so every build compiles from scratch.
set -euo pipefail

if [ "$#" -lt 2 ]; then echo "usage: bash scripts/release/mac-ci.sh <tag> <out-dir> [--sign]"; exit 2; fi
tag="$1"
out="$2"
sign="${3:-}"
if [ -n "$sign" ] && [ "$sign" != "--sign" ]; then echo "unknown option $sign: say --sign or nothing"; exit 2; fi

v=$(sed -n 's/^version = "\(.*\)"/\1/p' harness/clients/desktop/Cargo.toml | head -n1)
if [ -n "$tag" ] && [ "v$v" != "$tag" ]; then echo "$tag but harness/clients/desktop/Cargo.toml is $v"; exit 1; fi
SOURCE_DATE_EPOCH=$(git log -1 --format=%ct HEAD)
export SOURCE_DATE_EPOCH

command -v rustup >/dev/null || curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none
export PATH="$HOME/.cargo/bin:$PATH"
rustup toolchain install
rustup target add aarch64-apple-darwin
# The shipped staging builds Performance's Rust views.
rustup target add wasm32-wasip2
node --version
corepack enable
xcodebuild -version | head -1
if xcodebuild -version | head -1 | grep -q 'Xcode 27'; then echo "Xcode 27 here: set this provider's Xcode to a 26.x it offers"; exit 1; fi

export CARGO_TERM_COLOR=never CARGO_INCREMENTAL=0
export RUSTFLAGS="--remap-path-prefix=$PWD=/build"
if ! node scripts/release/desktop-package.mjs --out dist-desktop ${sign:+"$sign"}; then
  # What rustc saw: the toolchain, the macro library's sections, and the failing rustc line.
  set +e
  ld -v 2>&1 | head -3; xcodebuild -version; rustc -vV
  env | grep -E '^(CARGO|RUST|MACOSX|SDKROOT|LDFLAGS|CFLAGS)' | grep -v -i -E 'token|key|password'
  for f in target/release/deps/librquickjs_macro-*.dylib; do
    ls -l "$f"; otool -l "$f" | grep -E 'sectname|segname' | sort | uniq -c | head -40
    nm -gU "$f" | grep -i rustc | head -5
  done
  cargo build --release -p orrery-desktop -j 1 -v 2>&1 | grep -E 'crate-name (rquickjs|quickjs_jit)|E0463|error' | tail -8
  exit 1
fi
ls -l dist-desktop

# The files alone: dist-desktop/app is the unpacked bundle.
mkdir -p "$out"
cp dist-desktop/*.dmg dist-desktop/*.app.tar.gz "$out/"
if [ -n "$sign" ]; then cp dist-desktop/*.app.tar.gz.sig "$out/"; fi
ls -l "$out"
