#!/usr/bin/env bash
# The install scripts against a fake release: real binaries, packaged the way
# harness-release.yml packages them, a manifest from make-manifest.mjs, served
# by `python -m http.server`. No network beyond 127.0.0.1.
#
#   harness/install/test/fake-release.sh <bin-dir> <target> [version]
#
#   # Windows host build (Git Bash):
#   harness/install/test/fake-release.sh "$CARGO_TARGET_DIR/release" x86_64-pc-windows-msvc
#   # Linux musl build (from cloud/deploy/relay/Dockerfile --target bin), in a container:
#   docker run --rm -v "$PWD:/src" -v "<bin-dir>:/bin-in" -w /src debian:bookworm-slim \
#     sh -c 'apt-get update -qq && apt-get install -y -qq python3 curl nodejs >/dev/null &&
#            bash harness/install/test/fake-release.sh /bin-in x86_64-unknown-linux-musl'
#
# Checks: a clean install of the binary-only archive (decision 0104) runs
# `orrery --version` and removes an extensions/ an older install left beside the
# binary; ORRERY_WITH_RELAY=1 runs `orrery install relay` and, if that fails,
# says so with orrery still installed; a reinstall works and leaves
# $HOME/.orrery/extensions alone (HOME is a temp dir); a pinned version that
# differs is refused; a target the release lacks is refused; a tampered archive
# is refused and nothing is installed.
set -euo pipefail

bin=${1:?usage: fake-release.sh <bin-dir> <target> [version]}
target=${2:?usage: fake-release.sh <bin-dir> <target> [version]}
version=${3:-0.0.0-test}
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
py=$(command -v python3 || command -v python)

work=$(mktemp -d)
srv=""
cleanup() {
  if [ -n "$srv" ]; then kill "$srv" 2>/dev/null || true; fi
  rm -rf "$work"
}
trap cleanup EXIT

pass() { printf 'PASS %s\n' "$*"; }
fail() {
  printf 'FAIL %s\n' "$*"
  exit 1
}

# ---------------------------------------------------------------- package
mkdir -p "$work/stage" "$work/rel"
ext=""
case "$target" in *windows*) ext=".exe" ;; esac
cp "$bin/orrery$ext" "$work/stage/"
home="$work/home"
mkdir -p "$home"
name="orrery-$version-$target"
if [ -n "$ext" ]; then
  (cd "$work/stage" && "$py" -m zipfile -c "$work/rel/$name.zip" "orrery$ext")
else
  chmod 755 "$work/stage/"*
  tar -C "$work/stage" -czf "$work/rel/$name.tar.gz" orrery
fi
# An extension zip beside it, as package-extensions writes: summed, never installed.
printf 'zip' >"$work/rel/git-$version-$target-rust.zip"

port=$((20000 + RANDOM % 20000))
base="http://127.0.0.1:$port"
node "$root/harness/install/make-manifest.mjs" --version "$version" --dir "$work/rel" \
  --base-url "$base" --allow-missing >/dev/null
cat "$work/rel/harness-latest.json"

(cd "$work/rel" && exec "$py" -m http.server "$port" --bind 127.0.0.1 >/dev/null 2>&1) &
srv=$!
for _ in $(seq 1 50); do
  curl -fsS "$base/harness-latest.json" >/dev/null 2>&1 && break
  sleep 0.1
done

run_install() { # run_install DIR [VAR=VALUE ...]
  local dir=$1
  shift
  env HOME="$home" ORRERY_MANIFEST_URL="$base/harness-latest.json" ORRERY_INSTALL_DIR="$dir" \
    ORRERY_TARGET="$target" "$@" sh "$root/landing/install.sh"
}

# ---------------------------------------------------------------- cases
out="$work/bin1"
mkdir -p "$out/extensions/old" "$work/lib/orrery/extensions/old"
run_install "$out" 2>"$work/log" || {
  cat "$work/log"
  fail "clean install"
}
cat "$work/log"
"$out/orrery$ext" --version >/dev/null || fail "installed orrery does not run"
pass "clean install: $("$out/orrery$ext" --version | head -n1)"
grep -q "git-$version-$target-rust.zip" "$work/rel/SHA256SUMS" || fail "the extension zip is not in SHA256SUMS"
if [ -n "$ext" ]; then left="$out/extensions"; else left="$work/lib/orrery/extensions"; fi
[ ! -e "$left" ] || fail "an older install's extensions/ left beside the binary"
pass "binary only; the old extensions/ beside it removed"

# `orrery install relay` lands with plan 46 wave 2: until then it fails, and the
# installer must say so with orrery already in place.
if run_install "$work/bin5" ORRERY_WITH_RELAY=1 2>"$work/log"; then
  pass "ORRERY_WITH_RELAY=1: orrery install relay ran"
else
  grep -q "orrery install relay" "$work/log" || fail "relay failure message: $(cat "$work/log")"
  [ -e "$work/bin5/orrery$ext" ] || fail "a failed relay install removed orrery"
  pass "ORRERY_WITH_RELAY=1 failure named, orrery kept: $(tail -n1 "$work/log")"
fi

mkdir -p "$home/.orrery/extensions/user-ext"
printf 'mine\n' >"$home/.orrery/extensions/user-ext/keep.txt"
run_install "$out" 2>"$work/log" || {
  cat "$work/log"
  fail "reinstall over an existing binary"
}
[ ! -e "$out/orrery$ext.old" ] || [ -n "$ext" ] || fail "reinstall left orrery.old behind"
[ -f "$home/.orrery/extensions/user-ext/keep.txt" ] || fail "reinstall removed another extension folder"
pass "reinstall over the existing binary; other extension folders kept"

if run_install "$work/bin2" ORRERY_VERSION=9.9.9 2>"$work/log"; then fail "pinned 9.9.9 accepted"; fi
grep -q "asked for 9.9.9" "$work/log" || fail "pin mismatch message: $(cat "$work/log")"
pass "pinned version mismatch refused: $(tail -n1 "$work/log")"

if env HOME="$home" ORRERY_MANIFEST_URL="$base/harness-latest.json" ORRERY_INSTALL_DIR="$work/bin3" \
  ORRERY_TARGET=riscv64-unknown-linux-musl sh "$root/landing/install.sh" 2>"$work/log"; then
  fail "missing target accepted"
fi
grep -q "no build for riscv64" "$work/log" || fail "missing target message: $(cat "$work/log")"
pass "target the release lacks refused: $(tail -n1 "$work/log")"

archive=$(ls "$work/rel/$name".*)
printf 'tampered' >>"$archive"
if run_install "$work/bin4" 2>"$work/log"; then fail "tampered archive accepted"; fi
grep -q "checksum mismatch" "$work/log" || fail "tamper message: $(cat "$work/log")"
[ ! -e "$work/bin4/orrery$ext" ] || fail "tampered archive installed something"
pass "tampered archive refused, nothing installed: $(tail -n1 "$work/log")"

echo "all install.sh cases passed ($target)"
