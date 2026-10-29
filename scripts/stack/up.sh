#!/bin/sh
# The whole platform on this machine: orrery-cloud, orrery-relay, a host node
# joined by device code (approved through the API), the CLI signed in.
#   scripts/stack/up.sh [--container] [--tls] [--no-build] [--stream <fixture.jsonl>]...
# Everything after is passed to stack.py (see its --help). Stop: scripts/stack/down.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
py=$(command -v python3 || command -v python)
exec "$py" "$here/stack.py" up "$@"
