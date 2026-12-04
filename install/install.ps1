<#
.SYNOPSIS
  Installs (or updates / uninstalls) PortPilot's `lpm` command-line tool.

.DESCRIPTION
  Works in Windows PowerShell 5.1 and PowerShell 7+ on Windows, macOS and Linux.
  Takes the prebuilt `lpm` binary for this OS/CPU, verifies its SHA-256
  against SHA256SUMS, installs it and puts it on PATH.

  Where the files come from (first match wins):
    1. -DownloadUrl / LPM_DOWNLOAD_URL: a web URL or a folder path
    2. the folder this script is in, then the current folder (default: the
       install folder made by scripts/package-local.ps1, e.g. a network share)
    3. -Releases / LPM_RELEASES (GitHub-style releases)

  From the install folder (or a share such as \\server\tools\lpm):
    .\install.ps1
  One-liner from a web server:
    irm https://YOUR_HOST/install.ps1 | iex
  With options:
    & ([scriptblock]::Create((irm https://YOUR_HOST/install.ps1))) -Version 1.2.0
  Settings can also come from environment variables (handy with `| iex`):
    LPM_VERSION, LPM_INSTALL_DIR, LPM_DOWNLOAD_URL, LPM_RELEASES, LPM_NO_PATH=1

.PARAMETER Version
  Version to install, e.g. 1.2.0 (default: latest).
.PARAMETER InstallDir
  Folder for lpm(.exe). Default: %LOCALAPPDATA%\Programs\lpm on Windows, ~/.local/bin elsewhere.
.PARAMETER DownloadUrl
  Web URL or local/network folder that directly holds the release files
  (lpm-<target>.zip/.tar.gz and SHA256SUMS). Overrides -Releases/-Version.
.PARAMETER Releases
  GitHub-style releases root, e.g. https://github.com/YOUR_ORG/lpm/releases
.PARAMETER Uninstall
  Stops PortPilot, removes the binary and the PATH entry (keeps your PortPilot data).
.PARAMETER NoPath
  Don't modify PATH.
#>
[CmdletBinding()]
param(
    [string]$Version = $env:LPM_VERSION,
    [string]$InstallDir = $env:LPM_INSTALL_DIR,
    [string]$DownloadUrl = $env:LPM_DOWNLOAD_URL,
    [string]$Releases = $env:LPM_RELEASES,
    [switch]$Uninstall,
    [switch]$NoPath
)
if ($env:LPM_NO_PATH -eq '1') { $NoPath = $true }

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'   # Invoke-WebRequest is very slow with the progress bar

# ---- the one place to change when the download location is decided ----------
$DefaultReleases = 'https://github.com/YOUR_ORG/lpm/releases'
# -----------------------------------------------------------------------------

function Write-Step([string]$Text) { Write-Host "==> $Text" -ForegroundColor Green }
function Stop-Install([string]$Text) { Write-Host "lpm install: $Text" -ForegroundColor Red; throw $Text }

$onWindows = ($PSVersionTable.PSEdition -eq 'Desktop') -or $IsWindows
$onMac = (-not $onWindows) -and $IsMacOS

# ---- target triple ------------------------------------------------------------
function Get-Target {
    if ($onWindows) {
        $arch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
        switch ($arch) {
            'AMD64' { return 'x86_64-pc-windows-msvc' }
            'ARM64' { return 'aarch64-pc-windows-msvc' }
            default { Stop-Install "unsupported Windows CPU '$arch' (need x64 or ARM64)" }
        }
    }
    $arch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
    $cpu = switch ($arch) { 'X64' { 'x86_64' } 'Arm64' { 'aarch64' } default { Stop-Install "unsupported CPU '$arch'" } }
    if ($onMac) { return "$cpu-apple-darwin" }
    return "$cpu-unknown-linux-musl"
}

if (-not $InstallDir) {
    $InstallDir = if ($onWindows) { Join-Path $env:LOCALAPPDATA 'Programs\lpm' } else { Join-Path $HOME '.local/bin' }
}
$exeName = if ($onWindows) { 'lpm.exe' } else { 'lpm' }
$exePath = Join-Path $InstallDir $exeName

# Stops the background service only if it runs from the binary being
# replaced: the PortPilot desktop app runs its own service on the same port,
# and `lpm daemon stop` would shut that one down too.
function Stop-RunningLpm {
    if (-not (Test-Path $exePath)) { return }
    $full = (Resolve-Path $exePath).Path
    $mine = @(Get-Process -Name 'lpm' -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $full })
    if ($mine.Count -eq 0) { return }
    try { & $exePath daemon stop *> $null } catch { }
    $mine | ForEach-Object { $_.WaitForExit(5000) | Out-Null }
}

function Set-UserPath([bool]$Add) {
    if ($NoPath) { return }
    if ($onWindows) {
        $current = [Environment]::GetEnvironmentVariable('Path', 'User')
        $parts = @($current -split ';' | Where-Object { $_ -and ($_.TrimEnd('\') -ne $InstallDir.TrimEnd('\')) })
        if ($Add) { $parts += $InstallDir }
        $new = ($parts -join ';')
        if ($new -ne $current) {
            [Environment]::SetEnvironmentVariable('Path', $new, 'User')
            Write-Step ($(if ($Add) { "Added $InstallDir to your user PATH" } else { "Removed $InstallDir from your user PATH" }))
        }
        if ($Add -and (($env:Path -split ';') -notcontains $InstallDir)) { $env:Path = "$env:Path;$InstallDir" }
    }
    elseif ($Add -and (($env:PATH -split ':') -notcontains $InstallDir)) {
        $env:PATH = "${env:PATH}:$InstallDir"
        Write-Host "Add this to your shell profile so 'lpm' is found in new terminals:" -ForegroundColor Yellow
        Write-Host "  export PATH=`"$InstallDir`:`$PATH`""
    }
}

# ---- uninstall ------------------------------------------------------------------
if ($Uninstall) {
    Write-Step "Stopping PortPilot"
    Stop-RunningLpm
    if (Test-Path $exePath) { Remove-Item $exePath -Force; Write-Step "Removed $exePath" }
    else { Write-Host "lpm is not installed in $InstallDir" }
    if ($onWindows -and (Test-Path $InstallDir) -and -not (Get-ChildItem $InstallDir -Force)) { Remove-Item $InstallDir -Force }
    Set-UserPath $false
    $data = if ($env:LPM_DATA_DIR) { $env:LPM_DATA_DIR } elseif ($onWindows) { Join-Path $env:APPDATA 'lpm' } elseif ($onMac) { Join-Path $HOME 'Library/Application Support/lpm' } else { Join-Path $HOME '.local/share/lpm' }
    Write-Host "Your PortPilot data (projects, logs) is kept in $data. Delete that folder to remove it too."
    return
}

# ---- download -------------------------------------------------------------------
if ([Net.ServicePointManager]::SecurityProtocol -notmatch 'Tls12') {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
}
$target = Get-Target
$ext = if ($onWindows) { 'zip' } else { 'tar.gz' }
$asset = "lpm-$target.$ext"
if (-not $Releases) { $Releases = $DefaultReleases }
$Version = "$Version".TrimStart('v')

# Local folder source: -DownloadUrl pointing at a folder, else this script's
# folder, else the current folder, when it holds the archive for this machine.
$LocalDir = $null
if ($DownloadUrl -and ($DownloadUrl -notmatch '^https?://') -and (Test-Path -LiteralPath $DownloadUrl -PathType Container)) {
    $LocalDir = (Resolve-Path -LiteralPath $DownloadUrl).Path
}
elseif (-not $DownloadUrl) {
    foreach ($d in @($PSScriptRoot, (Get-Location).Path)) {
        if ($d -and (Test-Path -LiteralPath (Join-Path $d $asset)) -and (Test-Path -LiteralPath (Join-Path $d 'SHA256SUMS'))) { $LocalDir = $d; break }
    }
}
if (-not $LocalDir) {
    if (-not $DownloadUrl) {
        $DownloadUrl = if ($Version) { "$($Releases.TrimEnd('/'))/download/v$Version" } else { "$($Releases.TrimEnd('/'))/latest/download" }
    }
    $DownloadUrl = $DownloadUrl.TrimEnd('/')
    if ($DownloadUrl -match 'YOUR_ORG') {
        Stop-Install "no $asset + SHA256SUMS in this folder, and no download location is set. Run this script from the PortPilot install folder (made by scripts/package-local.ps1), or set LPM_DOWNLOAD_URL to a URL or folder that has them."
    }
}

function Get-ReleaseFile([string]$Name, [string]$Dest) {
    if ($LocalDir) { Copy-Item -LiteralPath (Join-Path $LocalDir $Name) -Destination $Dest -Force }
    else { Invoke-WebRequest -Uri "$DownloadUrl/$Name" -OutFile $Dest -UseBasicParsing }
}

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("lpm-install-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    Write-Step ("Getting $asset from " + $(if ($LocalDir) { "folder $LocalDir" } else { $DownloadUrl }))
    $archive = Join-Path $tmp $asset
    Get-ReleaseFile $asset $archive
    $sums = Join-Path $tmp 'SHA256SUMS'
    Get-ReleaseFile 'SHA256SUMS' $sums

    $line = Get-Content $sums | Where-Object { ($_ -split '\s+')[-1].TrimStart('*') -eq $asset } | Select-Object -First 1
    if (-not $line) { Stop-Install "SHA256SUMS has no entry for $asset" }
    $expected = ($line -split '\s+')[0].ToLower()
    $actual = (Get-FileHash -Algorithm SHA256 $archive).Hash.ToLower()
    if ($expected -ne $actual) { Stop-Install "checksum mismatch for $asset (expected $expected, got $actual)" }
    Write-Step "Checksum OK"

    $unpack = Join-Path $tmp 'x'
    New-Item -ItemType Directory -Path $unpack | Out-Null
    if ($ext -eq 'zip') { Expand-Archive -Path $archive -DestinationPath $unpack -Force }
    else { tar -xzf $archive -C $unpack; if ($LASTEXITCODE) { Stop-Install "could not unpack $asset" } }
    $bin = Get-ChildItem -Path $unpack -Recurse -Filter $exeName | Select-Object -First 1
    if (-not $bin) { Stop-Install "$exeName not found inside $asset" }

    Stop-RunningLpm   # an older daemon would lock the file on Windows
    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    Copy-Item $bin.FullName $exePath -Force
    if (-not $onWindows) { chmod 755 $exePath }
    if ($onMac) { try { xattr -d com.apple.quarantine $exePath 2>$null } catch { } }
    Write-Step "Installed $exePath"
}
finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}

Set-UserPath $true
$installed = & $exePath --version
Write-Host ""
Write-Host "$installed is ready. Open a new terminal and run:" -ForegroundColor Green
Write-Host "  lpm         ports widget (x kills, f full page, q quits)"
Write-Host "  lpm ui      full page: projects, services, logs"
Write-Host "  lpm help    all commands"
