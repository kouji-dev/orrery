# Try the ADE (`orrery --ade`) from this checkout's build, by hand: `pnpm ade:try`.
#
# A dev home (ORRERY_HOME, default ~/.orrery-dev), so the installed Orrery and ~/.orrery are never touched; the ADE
# opens in this checkout (-Scratch: a throwaway git folder with one change instead). It builds `orrery` with its shipped extensions (`pnpm orrery:build`) and
# `orrery-app` when any is missing (-Build rebuilds), copies them aside (another worktree's build may replace the
# shared ones; the shipped launchers, Claude Code and Codex among them, come with them), links the Orrery launcher,
# the JSX and Rust Changes views, the Files tree and Performance with `orrery ext dev`, then opens the ADE in this terminal.
#
#   pnpm ade:try                 # build if needed, link, open
#   pnpm ade:try -Build       # rebuild first
#   pnpm ade:try -Window      # open the window instead (`orrery --ade --window`)
#   pnpm ade:try -Clean       # stop the dev node and delete what this script made
#   pnpm ade:try -Scratch     # open it in a throwaway git folder instead of this checkout
#   pnpm ade:try -Workspace <folder>  # open it in any folder
#
# Limits: PowerShell 7 (`pwsh`) or later; the Rust view needs `rustup target add wasm32-wasip2` for the
# toolchain in rust-toolchain.toml (the script says so if it is missing); quitting the ADE leaves its agents
# running in the dev node (`-Clean` stops it, and so does the next run, which replaces the copies); an ADE from the
# last run still open stops the next one, which says to quit it.
param([switch]$Build, [switch]$Window, [switch]$Clean, [switch]$Scratch, [string]$Workspace)
$ErrorActionPreference = 'Stop'

$repo = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$exe  = if ($IsWindows -or $env:OS -eq 'Windows_NT') { '.exe' } else { '' }
$home_ = if ($env:ORRERY_HOME) { $env:ORRERY_HOME } else { Join-Path $HOME '.orrery-dev' }
$bin  = Join-Path ([IO.Path]::GetTempPath()) 'orrery-ade-try'
$scratchDir = Join-Path ([IO.Path]::GetTempPath()) 'orrery-ade-try-ws'
$ws   = if ($Scratch) { $scratchDir } elseif ($Workspace) { (Resolve-Path $Workspace).Path } else { $repo }
$env:ORRERY_HOME = $home_

if ($Clean) {
    $o = Join-Path $bin "orrery$exe"
    if (Test-Path $o) { & $o node down 2>$null }
    foreach ($p in @($scratchDir, $bin)) { if (Test-Path $p) { Remove-Item -Recurse -Force $p } }
    Write-Host "Stopped the dev node and removed $scratchDir and $bin. The dev home $home_ is kept (pnpm orrery:reset deletes it)."
    return
}

# 1. The build, where cargo puts it (CARGO_TARGET_DIR when set).
$target = (cargo metadata --format-version 1 --no-deps --manifest-path (Join-Path $repo 'Cargo.toml') | ConvertFrom-Json).target_directory
$built  = @("orrery$exe", "orrery-app$exe", 'extensions') | ForEach-Object { Join-Path $target "debug/$_" }
if ($Build -or ($built | Where-Object { -not (Test-Path $_) })) {
    # `orrery` with Orrery's own extensions staged beside it (the launchers among them), as an install has them.
    Write-Host 'Building orrery, its extensions and orrery-app...' -ForegroundColor Cyan
    node (Join-Path $repo 'scripts/dev/orrery-dev.mjs') build
    if ($LASTEXITCODE) { throw "the build failed: fix it, then run pnpm ade:try again" }
    cargo build --manifest-path (Join-Path $repo 'Cargo.toml') -p orrery-app -j 4
    if ($LASTEXITCODE) { throw "the build failed: fix it, then run pnpm ade:try again" }
}
if (Test-Path $bin) {
    # The last run's dev node runs from these copies: stop it (its agents with it) so they can be replaced.
    $old = Join-Path $bin "orrery$exe"
    if (Test-Path $old) { & $old node down 2>$null | Out-Null }
    try { Remove-Item -Recurse -Force $bin -ErrorAction Stop }
    catch { throw "an ADE from an earlier pnpm ade:try is still open and holds $bin`: quit it (ctrl+space q), then run this again" }
}
New-Item -ItemType Directory -Force $bin | Out-Null
Copy-Item $built $bin -Recurse -Force
$o = Join-Path $bin "orrery$exe"
$env:PATH = "$bin$([IO.Path]::PathSeparator)$env:PATH"   # this `orrery` first, for the Orrery launcher's detect

# 2. A workspace with something for the Changes views to show.
if ($Scratch -and -not (Test-Path (Join-Path $ws '.git'))) {
    New-Item -ItemType Directory -Force $ws | Out-Null
    git -C $ws init -q
    'hello' | Set-Content (Join-Path $ws 'README.md')
    git -C $ws add README.md
    git -C $ws -c user.email=try@example.invalid -c user.name=try commit -q -m start
    'a change for the views to find' | Set-Content (Join-Path $ws 'changed.txt')
}
Set-Location $ws

# 3. What to try, linked as an author links an extension (decision 0147).
Write-Host "`nLinking the extensions (the Rust view builds to WebAssembly the first time: a minute or two)..." -ForegroundColor Cyan
$ext = Join-Path $repo 'harness/extensions'
foreach ($p in @('launchers/orrery', 'examples/changes', 'examples/changes-rs', 'views/files', 'views/performance')) {
    & $o ext dev (Join-Path $ext $p) --yes
    if ($LASTEXITCODE) { Write-Warning "linking $p failed (above); the rest still opens" }
}

Write-Host @"

Ready. Dev home: $home_   Workspace: $ws
  ctrl+space ?   the keys            ctrl+space t   new agent (Orrery, or "Other command..." -> claude / codex)
  ctrl+space e   extensions          ctrl+space m   machines            ctrl+space l   layout
  ctrl+space q   quit (agents keep running: pnpm ade:try -Clean stops them)
Rust rebuild on save: edit $ext/examples/changes-rs/src/lib.rs while the ADE runs.

"@ -ForegroundColor Green
if ($Window) { & $o --ade --window } else { & $o --ade }
