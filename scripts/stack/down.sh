#!/bin/sh
# Stop what scripts/stack/up.sh started: its own PIDs only, and the Docker
# containers its node labelled.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
py=$(command -v python3 || command -v python)
exec "$py" "$here/stack.py" down "$@"
