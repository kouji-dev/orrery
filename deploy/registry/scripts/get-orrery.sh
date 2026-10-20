#!/usr/bin/env bash
# Download the newest released `orrery` (harness-v* tag) and put its path in $ORRERY.
set -euo pipefail
tag=$(gh release list --repo kouji-dev/orrery --limit 50 --json tagName \
  -q '[.[] | select(.tagName | startswith("harness-v"))][0].tagName')
dir="${RUNNER_TEMP:-/tmp}/orrery"
mkdir -p "$dir"
gh release download "$tag" --repo kouji-dev/orrery \
  --pattern 'orrery-*-x86_64-unknown-linux-musl.tar.gz' --dir "$dir" --clobber
tar -xzf "$dir"/orrery-*.tar.gz -C "$dir"
bin=$(find "$dir" -name orrery -type f | head -1)
chmod +x "$bin"
"$bin" --version
echo "ORRERY=$bin" >> "$GITHUB_ENV"
