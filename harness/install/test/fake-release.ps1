# install.ps1 against a fake release (the PowerShell twin of fake-release.sh):
# real Windows binaries zipped as harness-release.yml does, a manifest from
# make-manifest.mjs, served by `python -m http.server` on 127.0.0.1.
#
#   pwsh harness/install/test/fake-release.ps1 -BinDir "$env:CARGO_TARGET_DIR\release"
#
# Checks: clean install (with the relay), its extensions\<id> land in
# $HOME\.orrery\extensions (HOME is a temp dir) and not beside orrery.exe;
# reinstall over it, which leaves other folders there alone; a pinned version
# that differs is refused; a tampered archive is refused and nothing installed.
# The user PATH is restored afterwards.
param(
    [Parameter(Mandatory)] [string]$BinDir,
    [string]$Version = '0.0.0-test'
)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..\..')
$installer = Join-Path $root 'landing\install.ps1'
$target = 'x86_64-pc-windows-msvc'
$work = Join-Path ([IO.Path]::GetTempPath()) ("orrery-fake-" + [Guid]::NewGuid().ToString('N'))
$rel = Join-Path $work 'rel'
$stage = Join-Path $work 'stage'
$fakeHome = Join-Path $work 'home'
New-Item -ItemType Directory -Force -Path $rel, $stage, $fakeHome | Out-Null
$savedUserPath = [Environment]::GetEnvironmentVariable('Path', 'User')
$server = $null

function Pass($m) { Write-Output "PASS $m" }
function Fail($m) { throw "FAIL $m" }
function Invoke-Installer([hashtable]$vars) {
    # A child pwsh, so `throw` in the installer is an exit code here and the
    # variables do not leak between cases. The home is the HOME / USERPROFILE
    # variables, as orrery and the installer read it; pwsh's own $HOME does not
    # follow them, so it is never what decides.
    $set = ($vars.GetEnumerator() | ForEach-Object { "`$env:$($_.Key) = '$($_.Value)';" }) -join ' '
    $log = Join-Path $work ("log-" + [Guid]::NewGuid().ToString('N') + '.txt')
    pwsh -NoProfile -NonInteractive -Command "`$env:HOME = '$fakeHome'; `$env:USERPROFILE = '$fakeHome'; $set & '$installer'" *> $log
    return @{ code = $LASTEXITCODE; log = (Get-Content -Raw $log) }
}

try {
    Copy-Item (Join-Path $BinDir 'orrery.exe'), (Join-Path $BinDir 'orrery-relay.exe') $stage
    $fakeExt = Join-Path $stage 'extensions\fake-ext'
    New-Item -ItemType Directory -Force -Path $fakeExt | Out-Null
    Set-Content -Path (Join-Path $fakeExt 'orrery.toml') -Value '[extension]'
    $name = "orrery-$Version-$target.zip"
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath (Join-Path $rel $name)
    $port = Get-Random -Minimum 20000 -Maximum 40000
    $base = "http://127.0.0.1:$port"
    node (Join-Path $root 'harness\install\make-manifest.mjs') --version $Version --dir $rel --base-url $base --allow-missing | Out-Null
    $py = (Get-Command python3, python -ErrorAction SilentlyContinue | Select-Object -First 1).Source
    $server = Start-Process -FilePath $py -ArgumentList '-m', 'http.server', $port, '--bind', '127.0.0.1' -WorkingDirectory $rel -PassThru -WindowStyle Hidden
    foreach ($i in 1..50) {
        try { Invoke-WebRequest -UseBasicParsing "$base/harness-latest.json" | Out-Null; break } catch { Start-Sleep -Milliseconds 100 }
    }
    $common = @{ ORRERY_MANIFEST_URL = "$base/harness-latest.json" }

    $dir = Join-Path $work 'bin1'
    $r = Invoke-Installer ($common + @{ ORRERY_INSTALL_DIR = $dir; ORRERY_WITH_RELAY = '1' })
    Write-Output $r.log
    if ($r.code -ne 0) { Fail 'clean install' }
    $v = & (Join-Path $dir 'orrery.exe') --version | Select-Object -First 1
    & (Join-Path $dir 'orrery-relay.exe') --version | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail 'orrery-relay.exe does not run' }
    Pass "clean install: $v"
    if (-not (Test-Path (Join-Path $fakeHome '.orrery\extensions\fake-ext\orrery.toml'))) { Fail 'extension not in ~\.orrery\extensions' }
    if (Test-Path (Join-Path $dir 'extensions')) { Fail 'extensions left beside orrery.exe' }
    Pass 'extensions in ~\.orrery\extensions, none beside orrery.exe'

    $keep = Join-Path $fakeHome '.orrery\extensions\user-ext\keep.txt'
    New-Item -ItemType Directory -Force -Path (Split-Path $keep) | Out-Null
    Set-Content -Path $keep -Value 'mine'
    $r = Invoke-Installer ($common + @{ ORRERY_INSTALL_DIR = $dir })
    if ($r.code -ne 0) { Write-Output $r.log; Fail 'reinstall' }
    if (-not (Test-Path $keep)) { Fail 'reinstall removed another extension folder' }
    Pass 'reinstall over the existing binary; other extension folders kept'

    $r = Invoke-Installer ($common + @{ ORRERY_INSTALL_DIR = (Join-Path $work 'bin2'); ORRERY_VERSION = '9.9.9' })
    if ($r.code -eq 0 -or $r.log -notmatch 'asked for 9.9.9') { Write-Output $r.log; Fail 'pin mismatch' }
    Pass 'pinned version mismatch refused'

    $zip = Join-Path $rel $name
    Add-Content -Path $zip -Value 'tampered'
    $dir4 = Join-Path $work 'bin4'
    $r = Invoke-Installer ($common + @{ ORRERY_INSTALL_DIR = $dir4 })
    if ($r.code -eq 0 -or $r.log -notmatch 'checksum mismatch') { Write-Output $r.log; Fail 'tamper' }
    if (Test-Path (Join-Path $dir4 'orrery.exe')) { Fail 'tampered archive installed something' }
    Pass 'tampered archive refused, nothing installed'

    Write-Output "all install.ps1 cases passed ($target)"
} finally {
    if ($server) { Stop-Process -Id $server.Id -ErrorAction SilentlyContinue }
    [Environment]::SetEnvironmentVariable('Path', $savedUserPath, 'User')
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $work
}
