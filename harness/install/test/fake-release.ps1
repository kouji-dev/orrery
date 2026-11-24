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
# and nothing installed. With orrery-app.exe in -BinDir the archive carries it,
# and the install makes the Start-menu shortcut (decision 0152 section 6), in a
# fake APPDATA: the person's own Start menu is never written.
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
    $withApp = Test-Path (Join-Path $BinDir 'orrery-app.exe')
    if ($withApp) { Copy-Item (Join-Path $BinDir 'orrery-app.exe') $stage }
    $name = "orrery-$Version-$target.zip"
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath (Join-Path $rel $name)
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
    $lnk = Join-Path $fakeHome 'AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Orrery ADE.lnk'
    if ($withApp) {
        if (-not (Test-Path $lnk)) { Write-Output $r.log; Fail 'no Start-menu shortcut beside an installed orrery-app.exe' }
        $made = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk)
        if ($made.TargetPath -ne (Join-Path $dir 'orrery-app.exe') -or $made.Arguments -ne '--window') { Fail "the shortcut runs $($made.TargetPath) $($made.Arguments)" }
        Pass 'the Start-menu shortcut runs orrery-app.exe --window'
    } elseif (Test-Path $lnk) {
        Fail 'a shortcut was made without orrery-app.exe'
    } else {
        Pass 'no orrery-app.exe in the archive: no shortcut'
    }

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
