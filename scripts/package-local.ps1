<#
.SYNOPSIS
  Builds the LPM install folder on this machine (no GitHub needed).

.DESCRIPTION
  Builds the web UI and `lpm` (with the UI embedded) in release mode for this
  computer, then writes into -OutDir:
    lpm-<target>.zip|.tar.gz   the binary
    LPM_*_setup.exe, LPM_*.msi desktop app installers (with -Desktop)
    SHA256SUMS                 checksums of every lpm-* archive in the folder
    install.ps1, install.sh    installers (they install from the folder they're in)
    README.txt                 how to install
  Run it on each OS you need (or copy archives from other machines into the same
  folder and run it again): SHA256SUMS always covers all archives present.
  Share the folder (e.g. \\server\tools\lpm) and people run install.ps1 from it.

.PARAMETER OutDir
  Install folder to create/update. Default: <repo>\release
.PARAMETER SkipBuild
  Package the existing target\release build.
.PARAMETER Desktop
  Also build the desktop app (tray, Ctrl+Alt+L widget) and copy its installers.
#>
[CmdletBinding()]
param(
    [string]$OutDir,
    [switch]$SkipBuild,
    [switch]$Desktop
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
if (-not $OutDir) { $OutDir = Join-Path $repo 'release' }
$onWindows = ($PSVersionTable.PSEdition -eq 'Desktop') -or $IsWindows

if ($onWindows) {
    $arch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
    $target = if ($arch -eq 'ARM64') { 'aarch64-pc-windows-msvc' } else { 'x86_64-pc-windows-msvc' }
} else {
    Write-Host "On macOS/Linux use scripts/package-local.sh" -ForegroundColor Yellow
    exit 2
}

Push-Location $repo
try {
    if (-not $SkipBuild) {
        Write-Host "==> web UI (npm run build)" -ForegroundColor Green
        Push-Location (Join-Path $repo 'web')
        try {
            if (-not (Test-Path 'node_modules')) { npm ci; if ($LASTEXITCODE) { throw "npm ci failed" } }
            npm run build
            if ($LASTEXITCODE) { throw "web build failed" }
        } finally { Pop-Location }
        Write-Host "==> cargo build --release -p lpm-server --bin lpm --features embed-ui" -ForegroundColor Green
        cargo build --release --locked -p lpm-server --bin lpm --features embed-ui
        if ($LASTEXITCODE) { throw "cargo build failed" }
    }
    $exe = Join-Path $repo 'target\release\lpm.exe'
    if (-not (Test-Path $exe)) { throw "$exe not found; run without -SkipBuild" }

    New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
    $archive = Join-Path $OutDir "lpm-$target.zip"
    $stage = Join-Path ([IO.Path]::GetTempPath()) ("lpm-pkg-" + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $stage | Out-Null
    try {
        Copy-Item $exe (Join-Path $stage 'lpm.exe')
        if (Test-Path $archive) { Remove-Item $archive -Force }
        Compress-Archive -Path (Join-Path $stage 'lpm.exe') -DestinationPath $archive
    } finally { Remove-Item -Recurse -Force $stage }

    if ($Desktop) {
        Write-Host "==> desktop app (tauri build)" -ForegroundColor Green
        $desk = Join-Path $repo 'apps\desktop'
        Push-Location $desk
        try {
            if (-not (Test-Path 'node_modules')) { npm ci; if ($LASTEXITCODE) { throw "npm ci failed" } }
            npx tauri build
            if ($LASTEXITCODE) { throw "tauri build failed" }
        } finally { Pop-Location }
        Get-ChildItem (Join-Path $desk 'src-tauri\target\release\bundle') -Recurse -File -Include *.msi, *-setup.exe |
            ForEach-Object { Copy-Item $_.FullName $OutDir -Force }
    }

    Copy-Item (Join-Path $repo 'install\install.ps1') $OutDir -Force
    Copy-Item (Join-Path $repo 'install\install.sh') $OutDir -Force
    $sums = Get-ChildItem $OutDir -File | Where-Object { $_.Name -match '^lpm-.+\.(zip|tar\.gz)$' } | Sort-Object Name | ForEach-Object {
        "{0}  {1}" -f (Get-FileHash -Algorithm SHA256 $_.FullName).Hash.ToLower(), $_.Name
    }
    # LF line endings so sha256sum/shasum on macOS/Linux read it too
    [IO.File]::WriteAllText((Join-Path $OutDir 'SHA256SUMS'), (($sums -join "`n") + "`n"))

    $version = (& $exe --version)
    @"
$version - install folder

Windows (PowerShell, from this folder):
    powershell -ExecutionPolicy Bypass -File .\install.ps1
macOS / Linux (if this folder has your lpm-*.tar.gz):
    sh ./install.sh

Then open a new terminal and run:  lpm
Desktop app (tray icon, Ctrl+Alt+L ports widget): run LPM_*_x64-setup.exe or LPM_*.msi if present.
Uninstall:  .\install.ps1 -Uninstall   |   sh ./install.sh --uninstall

Files: $((($sums | ForEach-Object { ($_ -split '\s+')[-1] }) -join ', '))
"@ | Set-Content -Encoding UTF8 (Join-Path $OutDir 'README.txt')

    Write-Host "==> Install folder ready: $OutDir" -ForegroundColor Green
    Get-ChildItem $OutDir | Select-Object Name, Length | Format-Table -AutoSize
} finally { Pop-Location }
