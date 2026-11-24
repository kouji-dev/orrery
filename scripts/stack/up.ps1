# The whole platform on this machine: orrery-cloud, orrery-relay, a host node
# joined by device code (approved through the API), the CLI signed in.
#   scripts/stack/up.ps1 [--container] [--tls] [--no-build] [--stream <fixture.jsonl>]...
#   scripts/stack/up.ps1 --lan <this computer's address>   another computer on the network can join
# Arguments go to stack.py (see its --help). Stop: scripts/stack/down.ps1
$ErrorActionPreference = 'Stop'
$py = (Get-Command python -ErrorAction SilentlyContinue) ?? (Get-Command python3)
& $py.Source (Join-Path $PSScriptRoot 'stack.py') up @args
exit $LASTEXITCODE
