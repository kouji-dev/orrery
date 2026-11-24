# Orrery harness installer for Windows: puts `orrery.exe` on this machine.
#
#   irm https://getorrery.dev/install.ps1 | iex
#
# Settings (environment variables, all optional):
#   ORRERY_VERSION=0.2.0       install this version instead of the latest
#   ORRERY_INSTALL_DIR=DIR     where the binary goes (default: ~\.orrery\bin,
#                              added to the user PATH). Only the binary:
#                              extensions are zips `orrery install <id>` fetches
#   ORRERY_WITH_RELAY=1        then `orrery install relay` (self-hosted relay),
#                              into ~\.orrery\extensions\relay
#   ORRERY_JOIN_ENV=FILE       a join file: `orrery node join --env-file FILE`,
#                              then `orrery node up --install`; deleted after
#   ORRERY_RELAY=URL           join this relay with a device code, then
#                              `orrery node up --install`
#   ORRERY_MANIFEST_URL=URL    the release manifest to read (mirrors, tests)
#   ORRERY_NO_PATH=1           do not touch the user PATH (tests, portable installs)
#
# The binary is `orrery.exe` in its own folder, never next to the desktop app
# (under %LOCALAPPDATA%\Programs\Orrery: `orrery-ade.exe` from 0.25.0,
# `Orrery.exe` before).

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

function Install-Orrery {
    $releases = 'https://github.com/kouji-dev/orrery-releases'
    $latest = 'https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/harness-latest.json'
    $target = if ($env:ORRERY_TARGET) { $env:ORRERY_TARGET } else { 'x86_64-pc-windows-msvc' }

    function Say([string]$m) { [Console]::Error.WriteLine("orrery-install: $m") }
    function Fail([string]$m) { throw "orrery-install: error: $m" }
    # https, or plain http to this machine only (a local mirror, tests).
    function Need-Https([string]$u, [string]$what) {
        $uri = $null
        if (-not [Uri]::TryCreate($u, [UriKind]::Absolute, [ref]$uri)) { Fail "$what is not a URL: $u" }
        if ($uri.Scheme -eq 'https') { return }
        if ($uri.Scheme -eq 'http' -and $uri.IsLoopback) { return }
        Fail "$what must be an https:// URL (plain http only to 127.0.0.1/localhost): $u"
    }

    if (-not $env:ORRERY_TARGET) {
        $arch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
        if ($arch -notin @('X64', 'Arm64')) { Fail "no build for CPU '$arch' (built: x64)" }
        # Arm64 Windows runs the x64 build under emulation.
    }

    $pin = ''
    if ($env:ORRERY_VERSION) { $pin = $env:ORRERY_VERSION -replace '^harness-', '' -replace '^v', '' }
    $manifestUrl = if ($env:ORRERY_MANIFEST_URL) { $env:ORRERY_MANIFEST_URL }
        elseif ($pin) { "$releases/releases/download/harness-v$pin/harness-latest.json" }
        else { $latest }

    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    Need-Https $manifestUrl 'the release manifest (ORRERY_MANIFEST_URL)'
    Say "reading $manifestUrl"
    try { $manifest = Invoke-RestMethod -UseBasicParsing -Uri $manifestUrl }
    catch { Fail "could not read the release manifest ($manifestUrl): $($_.Exception.Message). Releases: $releases/releases (pin one with ORRERY_VERSION=X.Y.Z)" }
    if (-not $manifest.version) { Fail "$manifestUrl is not a harness manifest (no version)" }
    if ($pin -and $manifest.version -ne $pin) { Fail "asked for $pin, the manifest says $($manifest.version)" }
    $entry = $manifest.targets.$target
    if (-not $entry -or -not $entry.url -or -not $entry.sha256) { Fail "release $($manifest.version) has no build for $target" }

    Need-Https $entry.url "the archive URL in $manifestUrl"

    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("orrery-install-" + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tmp | Out-Null
    try {
        $name = [IO.Path]::GetFileName(([Uri]$entry.url).AbsolutePath)
        $archive = Join-Path $tmp $name
        Say "downloading orrery $($manifest.version) ($target)"
        try { Invoke-WebRequest -UseBasicParsing -Uri $entry.url -OutFile $archive }
        catch { Fail "download failed: $($entry.url): $($_.Exception.Message)" }
        $got = (Get-FileHash -Algorithm SHA256 -Path $archive).Hash.ToLowerInvariant()
        if ($got -ne $entry.sha256.ToLowerInvariant()) {
            Fail "checksum mismatch for ${name}: expected $($entry.sha256), got $got. Nothing was installed."
        }

        $x = Join-Path $tmp 'x'
        Expand-Archive -Path $archive -DestinationPath $x -Force
        if (-not (Test-Path (Join-Path $x 'orrery.exe'))) { Fail 'the archive has no orrery.exe' }

        $dir = if ($env:ORRERY_INSTALL_DIR) { $env:ORRERY_INSTALL_DIR } else { Join-Path $HOME '.orrery\bin' }
        New-Item -ItemType Directory -Force -Path $dir | Out-Null

        # The ADE (`orrery --ade`) rides beside orrery.exe when the archive has it.
        $bins = @('orrery.exe') + @('orrery-app.exe' | Where-Object { Test-Path (Join-Path $x $_) })
        foreach ($bin in $bins) {
            $dest = Join-Path $dir $bin
            if (Test-Path $dest) {
                # A running node keeps its .exe locked against writes, not
                # against a rename: move it aside, never stop the process.
                $old = "$dest.old"
                Remove-Item -Force -ErrorAction SilentlyContinue $old
                if (Test-Path $old) { $old = "$dest.$([DateTime]::UtcNow.ToString('yyyyMMddHHmmss')).old" }
                Move-Item -Force -Path $dest -Destination $old
            }
            Copy-Item -Path (Join-Path $x $bin) -Destination $dest
            Say "installed $dest"
        }
        # A leftover extensions\ beside orrery.exe (an older install) goes; the
        # archive carries none (decision 0104).
        $oldExt = Join-Path $dir 'extensions'
        if (Test-Path $oldExt) { Remove-Item -Recurse -Force $oldExt }
        Get-ChildItem -Path $dir -Filter '*.old' -ErrorAction SilentlyContinue |
            ForEach-Object { Remove-Item -Force -ErrorAction SilentlyContinue $_.FullName }

        $orrery = Join-Path $dir 'orrery.exe'
        & $orrery --version *> $null
        if ($LASTEXITCODE -ne 0) { Fail "$orrery does not run on this machine" }

        # The relay is a hidden extension in the same release (decision 0104 section 4).
        if ($env:ORRERY_WITH_RELAY -eq '1') {
            Say 'installing the relay: orrery install relay'
            & $orrery install relay --yes
            if ($LASTEXITCODE -ne 0) {
                Fail "orrery is installed, but ``orrery install relay`` failed (this orrery may predate it); run it again, or use the relay image ghcr.io/kouji-dev/orrery-relay"
            }
        }

        if ($env:ORRERY_NO_PATH -eq '1') {
            Say "ORRERY_NO_PATH=1: your PATH is untouched; run $orrery"
        } else {
            $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
            $parts = @($userPath -split ';' | Where-Object { $_ })
            if ($parts -notcontains $dir) {
                [Environment]::SetEnvironmentVariable('Path', (($parts + $dir) -join ';'), 'User')
                Say "added $dir to your PATH (new terminals see it)"
            }
        }
        if (($env:Path -split ';') -notcontains $dir) { $env:Path = "$env:Path;$dir" }

        # The window's Start-menu shortcut (decision 0152 section 6): per-user, the
        # same file the tray makes for an install older than this. Never fatal.
        $app = Join-Path $dir 'orrery-app.exe'
        if ((Test-Path $app) -and $env:APPDATA) {
            $lnk = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Orrery ADE.lnk'
            try {
                New-Item -ItemType Directory -Force -Path (Split-Path $lnk) | Out-Null
                $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk)
                $shortcut.TargetPath = $app
                $shortcut.Arguments = '--window'
                $shortcut.WorkingDirectory = $env:USERPROFILE
                $shortcut.Save()
                Say "added Orrery ADE to the Start menu (delete $lnk to remove it)"
            } catch {
                Say "the Start-menu shortcut was not made ($($_.Exception.Message)): the ADE's tray can add it, or run $app --window"
            }
        }

        if ($env:ORRERY_JOIN_ENV) {
            if (-not (Test-Path $env:ORRERY_JOIN_ENV)) { Fail "ORRERY_JOIN_ENV=$($env:ORRERY_JOIN_ENV) does not exist" }
            Say "joining Orrery Cloud with $($env:ORRERY_JOIN_ENV)"
            & $orrery node join --env-file $env:ORRERY_JOIN_ENV
            if ($LASTEXITCODE -ne 0) { Fail "orrery node join failed; $($env:ORRERY_JOIN_ENV) is kept for a retry" }
            Remove-Item -Force $env:ORRERY_JOIN_ENV
            $status = & $orrery --json node status 2>$null
            if (-not ($status -match '"running":true')) { & $orrery node up --install }
        } elseif ($env:ORRERY_RELAY) {
            Say "joining $($env:ORRERY_RELAY): approve the code it shows in the web app"
            & $orrery node join $env:ORRERY_RELAY
            if ($LASTEXITCODE -ne 0) { Fail 'orrery node join failed' }
            & $orrery node up --install
        } else {
            Say 'next: orrery                              start a session here'
            Say '      orrery node join https://<relay>    enrol this machine with Orrery Cloud'
        }
    } finally {
        Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $tmp
    }
}

Install-Orrery
