# Stop what scripts/stack/up.ps1 started: its own PIDs only (never by name),
# and the Docker containers its node labelled.
$ErrorActionPreference = 'Stop'
$py = (Get-Command python -ErrorAction SilentlyContinue) ?? (Get-Command python3)
& $py.Source (Join-Path $PSScriptRoot 'stack.py') down @args
exit $LASTEXITCODE
