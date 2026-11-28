# Build a standalone Blind-Binder setup program.
# Requires Rust and Inno Setup 6 (https://jrsoftware.org/isdl.php).
$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$env:Path = "$env:USERPROFILE\.cargo\bin;" + $env:Path

function Read-AppVersion {
    $cargo = Get-Content -Raw (Join-Path $Root "Cargo.toml")
    $inPackage = $false
    foreach ($line in ($cargo -split "`n")) {
        if ($line -match '^\[(.+)\]') {
            $inPackage = $Matches[1] -eq "package"
            continue
        }
        if ($inPackage -and $line -match '^\s*version\s*=\s*"([^"]+)"') {
            return $Matches[1]
        }
    }
    throw "Could not read version from Cargo.toml"
}

function Find-Iscc {
    $candidates = @(
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    )
    foreach ($path in $candidates) {
        if (Test-Path $path) { return $path }
    }
    $cmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    return $null
}

& (Join-Path $PSScriptRoot "make-icon.ps1")

$version = Read-AppVersion
$parts = @($version.Split("."))
while ($parts.Count -lt 4) { $parts += "0" }
$quad = ($parts[0..3] -join ".")

if ([string]::IsNullOrWhiteSpace($env:RUSTFLAGS)) {
    $env:RUSTFLAGS = "-C target-feature=+crt-static"
} elseif ($env:RUSTFLAGS -notmatch "crt-static") {
    $env:RUSTFLAGS = "$env:RUSTFLAGS -C target-feature=+crt-static"
}

Push-Location $Root
try {
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build failed with exit code $LASTEXITCODE"
    }
} finally {
    Pop-Location
}

$iscc = Find-Iscc
if (-not $iscc) {
    throw "Inno Setup 6 was not found. Install it from https://jrsoftware.org/isdl.php and run this script again."
}

$iss = Join-Path $PSScriptRoot "Blind-Binder.iss"
& $iscc "/DMyAppVersion=$version" "/DMyAppVersionQuad=$quad" $iss
if ($LASTEXITCODE -ne 0) {
    throw "Inno Setup compiler failed with exit code $LASTEXITCODE"
}

$setup = Join-Path $Root "dist\Blind-Binder-Setup-$version.exe"
Write-Host "Installer: $setup"
