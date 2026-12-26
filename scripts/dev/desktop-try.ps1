# Stage the dev home for Orrery Desktop by hand: `pnpm desktop:try`, then `pnpm desktop:dev` opens the window.
#
# A dev home (ORRERY_HOME, default ~/.orrery-dev), so the installed Orrery and ~/.orrery are never touched. It builds
# `orrery` with its shipped extensions (`pnpm orrery:build`), copies them aside (another worktree's build may replace
# the shared ones; the shipped launchers come with them), and links the Orrery launcher, the Changes and Files views
# and Performance with `orrery ext dev`. `pnpm desktop:dev` runs its node from that copy.
#
#   pnpm desktop:try                 # build if needed, copy, link
#   pnpm desktop:try -Build          # rebuild first
#   pnpm desktop:try -Clean          # stop the dev node and delete what this script made
#   pnpm desktop:try -Scratch        # use a throwaway git folder with one change as the workspace
#   pnpm desktop:try -Workspace <folder>  # use any folder as the workspace
#
# Limits: PowerShell 7 (`pwsh`) or later; the Rust view needs `rustup target add wasm32-wasip2` for the
# toolchain in rust-toolchain.toml (the script says so if it is missing); the dev node keeps its agents running
# until `-Clean` stops it, and the next run stops it too, which replaces the copies.
param([switch]$Build, [switch]$Clean, [switch]$Scratch, [string]$Workspace)
$ErrorActionPreference = 'Stop'

$repo = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$exe  = if ($IsWindows -or $env:OS -eq 'Windows_NT') { '.exe' } else { '' }
$home_ = if ($env:ORRERY_HOME) { $env:ORRERY_HOME } else { Join-Path $HOME '.orrery-dev' }
$bin  = Join-Path ([IO.Path]::GetTempPath()) 'orrery-desktop-try'
$scratchDir = Join-Path ([IO.Path]::GetTempPath()) 'orrery-desktop-try-ws'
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
$built  = @("orrery$exe", 'extensions') | ForEach-Object { Join-Path $target "debug/$_" }
if ($Build -or ($built | Where-Object { -not (Test-Path $_) })) {
    # `orrery` with Orrery's own extensions staged beside it (the launchers among them), as an install has them.
    Write-Host 'Building orrery and its extensions...' -ForegroundColor Cyan
    node (Join-Path $repo 'scripts/dev/orrery-dev.mjs') build
    if ($LASTEXITCODE) { throw "the build failed: fix it, then run pnpm desktop:try again" }
}
if (Test-Path $bin) {
    # The last run's dev node runs from these copies: stop it (its agents with it) so they can be replaced.
    $old = Join-Path $bin "orrery$exe"
    if (Test-Path $old) { & $old node down 2>$null | Out-Null }
    try { Remove-Item -Recurse -Force $bin -ErrorAction Stop }
    catch { throw "the dev node from an earlier pnpm desktop:try still holds $bin`: close Orrery Desktop, run pnpm desktop:try -Clean, then run this again" }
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
foreach ($p in @('launchers/orrery', 'views/changes', 'views/files', 'views/performance')) {
    & $o ext dev (Join-Path $ext $p) --yes
    if ($LASTEXITCODE) { Write-Warning "linking $p failed (above); the rest still opens" }
}

Write-Host "`nReady. Dev home: $home_   Workspace: $ws" -ForegroundColor Green
Write-Host "Open Orrery Desktop on it with: pnpm desktop:dev (pnpm desktop:try -Clean stops the dev node)" -ForegroundColor Green
