# install.ps1 against a fake release (the PowerShell twin of fake-release.sh):
# real Windows binaries zipped as harness-release.yml does, a manifest from
# make-manifest.mjs, served by `python -m http.server` on 127.0.0.1.
#
#   pwsh harness/install/test/fake-release.ps1 -BinDir "$env:CARGO_TARGET_DIR\release"
#
# Checks: clean install of the binary-only archive (decision 0104), which removes
# an extensions\ an older install left beside orrery.exe; ORRERY_WITH_RELAY=1
# runs `orrery install relay` and, if that fails, says so with orrery kept;
# reinstall over it, which leaves $HOME\.orrery\extensions alone (HOME is a temp
# dir); a pinned version that differs is refused; a tampered archive is refused
# and nothing installed. The archive carries orrery alone, even with an
# orrery-app.exe in -BinDir. An older install's orrery-app.exe and its Start-menu
# shortcut (in a fake APPDATA: the person's own Start menu is never written) are
# removed; a shortcut of the same name that runs another program stays; a
# leftover exe in use is a warning and the install still succeeds.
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
    pwsh -NoProfile -NonInteractive -Command "`$env:HOME = '$fakeHome'; `$env:USERPROFILE = '$fakeHome'; `$env:APPDATA = '$fakeHome\AppData\Roaming'; $set & '$installer'" *> $log
    return @{ code = $LASTEXITCODE; log = (Get-Content -Raw $log) }
}

try {
    Copy-Item (Join-Path $BinDir 'orrery.exe') $stage
    $name = "orrery-$Version-$target.zip"
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath (Join-Path $rel $name)
    # A stray orrery-app.exe in -BinDir is not staged: the archive holds orrery alone.
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zipCheck = [IO.Compression.ZipFile]::OpenRead((Join-Path $rel $name))
    try { $entries = @($zipCheck.Entries.FullName) } finally { $zipCheck.Dispose() }
    if (($entries -join ',') -ne 'orrery.exe') { Fail "the archive holds $($entries -join ', '), not orrery alone" }
    # An extension zip beside it, as package-extensions writes: summed, never installed.
    Set-Content -Path (Join-Path $rel "git-$Version-$target-rust.zip") -Value 'zip'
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
    New-Item -ItemType Directory -Force -Path (Join-Path $dir 'extensions\old') | Out-Null
    $r = Invoke-Installer ($common + @{ ORRERY_INSTALL_DIR = $dir })
    Write-Output $r.log
    if ($r.code -ne 0) { Fail 'clean install' }
    $v = & (Join-Path $dir 'orrery.exe') --version | Select-Object -First 1
    Pass "clean install: $v"
    if ((Get-Content -Raw (Join-Path $rel 'SHA256SUMS')) -notmatch "git-$Version-$target-rust\.zip") { Fail 'the extension zip is not in SHA256SUMS' }
    if (Test-Path (Join-Path $dir 'extensions')) { Fail "an older install's extensions left beside orrery.exe" }
    Pass 'binary only; the old extensions\ beside it removed'
    if (Test-Path (Join-Path $dir 'orrery-app.exe')) { Fail 'a clean install left orrery-app.exe' }
    Pass 'binary only: no orrery-app.exe installed'

    # An older install's leftovers: its orrery-app.exe and its shortcut to that exe are removed.
    $lnk = Join-Path $fakeHome 'AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Orrery ADE.lnk'
    function New-Shortcut([string]$path, [string]$target) {
        New-Item -ItemType Directory -Force -Path (Split-Path $path) | Out-Null
        $s = (New-Object -ComObject WScript.Shell).CreateShortcut($path)
        $s.TargetPath = $target
        $s.Save()
    }
    $dirOld = Join-Path $work 'bin3'
    New-Item -ItemType Directory -Force -Path $dirOld | Out-Null
    Set-Content -Path (Join-Path $dirOld 'orrery-app.exe') -Value 'old'
    New-Shortcut $lnk (Join-Path $dirOld 'orrery-app.exe')
    $r = Invoke-Installer ($common + @{ ORRERY_INSTALL_DIR = $dirOld })
    if ($r.code -ne 0) { Write-Output $r.log; Fail 'install over an older orrery-app.exe' }
    if (Test-Path (Join-Path $dirOld 'orrery-app.exe')) { Fail 'the leftover orrery-app.exe stayed' }
    if (Test-Path $lnk) { Fail 'the shortcut to the leftover orrery-app.exe stayed' }
    Pass 'an older orrery-app.exe and its shortcut removed'

    # A shortcut of the same name that runs another program is not ours: it stays.
    New-Shortcut $lnk (Join-Path $fakeHome 'elsewhere.exe')
    $r = Invoke-Installer ($common + @{ ORRERY_INSTALL_DIR = (Join-Path $work 'bin7') })
    if ($r.code -ne 0) { Write-Output $r.log; Fail 'install beside a shortcut to another program' }
    if (-not (Test-Path $lnk)) { Fail 'a shortcut to another program was removed' }
    Pass 'a same-named shortcut to another program stays'
    Remove-Item -Force $lnk

    # A leftover orrery-app.exe in use (a running old ADE) is a warning, never a failed install.
    $dirLocked = Join-Path $work 'bin8'
    New-Item -ItemType Directory -Force -Path $dirLocked | Out-Null
    $locked = Join-Path $dirLocked 'orrery-app.exe'
    Set-Content -Path $locked -Value 'old'
    $hold = [IO.File]::Open($locked, 'Open', 'Read', 'None')
    try { $r = Invoke-Installer ($common + @{ ORRERY_INSTALL_DIR = $dirLocked }) } finally { $hold.Dispose() }
    if ($r.code -ne 0) { Write-Output $r.log; Fail 'a leftover in use failed the install' }
    if ($r.log -notmatch 'in use') { Write-Output $r.log; Fail 'no warning for a leftover in use' }
    if (-not (Test-Path $locked)) { Fail 'the leftover in use was removed' }
    Pass 'a leftover orrery-app.exe in use: a warning, the install succeeds'

    # `orrery install relay` lands with plan 46 wave 2: until then it fails, and
    # the installer must say so with orrery already in place.
    $dir5 = Join-Path $work 'bin5'
    $r = Invoke-Installer ($common + @{ ORRERY_INSTALL_DIR = $dir5; ORRERY_WITH_RELAY = '1' })
    if ($r.code -eq 0) {
        Pass 'ORRERY_WITH_RELAY=1: orrery install relay ran'
    } else {
        if ($r.log -notmatch 'orrery install relay') { Write-Output $r.log; Fail 'relay failure message' }
        if (-not (Test-Path (Join-Path $dir5 'orrery.exe'))) { Fail 'a failed relay install removed orrery.exe' }
        Pass 'ORRERY_WITH_RELAY=1 failure named, orrery.exe kept'
    }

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
