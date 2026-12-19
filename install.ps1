# Kiwi One-Line Universal Installer & Uninstaller for Windows (PowerShell 5.1 & 7+)
# https://github.com/Tribal-Chief-001/Kiwi
#
# Install:
#   irm https://raw.githubusercontent.com/Tribal-Chief-001/Kiwi/main/install.ps1 | iex
# Uninstall:
#   $env:KIWI_UNINSTALL="1"; irm https://raw.githubusercontent.com/Tribal-Chief-001/Kiwi/main/install.ps1 | iex
#
# Optional environment variables:
#   $env:KIWI_VERSION         Pin a specific release tag (e.g. "v1.2.0"); defaults to latest
#   $env:KIWI_INSTALL_DIR     Override install directory (defaults to %USERPROFILE%\.kiwi\bin)
#   $env:KIWI_SKIP_CHECKSUM   Set to "1" to bypass SHA256 failure if .sha256 cannot be fetched

param(
    [switch]$Uninstall
)

$ErrorActionPreference = "Stop"

$Repo = "Tribal-Chief-001/Kiwi"
$InstallDir = if (![string]::IsNullOrWhiteSpace($env:KIWI_INSTALL_DIR)) {
    $env:KIWI_INSTALL_DIR.TrimEnd('\')
} else {
    Join-Path $env:USERPROFILE ".kiwi\bin"
}
$ExeDest = Join-Path $InstallDir "kiwi.exe"
$ShouldUninstall = $Uninstall -or ($env:KIWI_UNINSTALL -eq "1")

if ($ShouldUninstall) {
    Write-Host "🥝 Uninstalling Kiwi..." -ForegroundColor Cyan
    $Removed = $false

    if (Test-Path -Path $ExeDest) {
        try {
            Remove-Item -Path $ExeDest -Force
            Write-Host "🗑️  Removed $ExeDest" -ForegroundColor Green
            $Removed = $true
        } catch {
            Write-Host "❌ Could not remove $ExeDest. Stop any running 'kiwi' process and retry." -ForegroundColor Red
            exit 1
        }
    }

    # Remove $InstallDir entry from User PATH if present
    $UserPath = [Environment]::GetEnvironmentVariable("PATH", "User")
    if (![string]::IsNullOrWhiteSpace($UserPath)) {
        $Parts = $UserPath -split ';' | Where-Object { $_ -and ($_.TrimEnd('\') -ine $InstallDir) }
        $CleanUserPath = $Parts -join ';'
        if ($CleanUserPath -ne $UserPath) {
            [Environment]::SetEnvironmentVariable("PATH", $CleanUserPath, "User")
            Write-Host "💡 Removed $InstallDir from your User PATH." -ForegroundColor Green
        }
    }

    if (![string]::IsNullOrWhiteSpace($env:PATH)) {
        $SessionParts = $env:PATH -split ';' | Where-Object { $_ -and ($_.TrimEnd('\') -ine $InstallDir) }
        $env:PATH = $SessionParts -join ';'
    }

    if ($Removed) {
        Write-Host "✅ Kiwi uninstalled successfully." -ForegroundColor Green
    } else {
        Write-Host "ℹ️  No Kiwi binary found at $ExeDest." -ForegroundColor Yellow
    }
    exit 0
}

Write-Host "🥝 Installing Kiwi: Zero-Hijack CLI Network Intelligence Engine for Windows..." -ForegroundColor Cyan

# Ensure TLS 1.2+ without downgrading TLS 1.3 on PowerShell 7 / modern Windows
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

$Arch = $env:PROCESSOR_ARCHITECTURE
if ($Arch -eq "ARM64") {
    Write-Host "ℹ️  Windows ARM64 detected — installing x64 binary (runs seamlessly under Windows 11 x64 emulation)." -ForegroundColor Cyan
}

$ZipName = "kiwi-windows-x86_64.zip"
$DownloadUrl = if (![string]::IsNullOrWhiteSpace($env:KIWI_VERSION)) {
    "https://github.com/$Repo/releases/download/$($env:KIWI_VERSION)/$ZipName"
} else {
    "https://github.com/$Repo/releases/latest/download/$ZipName"
}
$ShaUrl = "$DownloadUrl.sha256"

if (!(Test-Path -Path $InstallDir)) {
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
}

$TempRoot = Join-Path $env:TEMP ("kiwi-install-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $TempRoot -Force | Out-Null
$TempZip = Join-Path $TempRoot $ZipName
$TempSha = Join-Path $TempRoot "$ZipName.sha256"
$TempExtract = Join-Path $TempRoot "extract"

try {
    Write-Host "⬇️  Downloading $ZipName from GitHub Releases..." -ForegroundColor Yellow
    try {
        Invoke-WebRequest -Uri $DownloadUrl -OutFile $TempZip -UseBasicParsing
    } catch {
        Write-Host "⚠️  Failed to download release archive from $DownloadUrl." -ForegroundColor Red
        if (Get-Command cargo -ErrorAction SilentlyContinue) {
            Write-Host "📦 Cargo detected! Compiling and installing from source..." -ForegroundColor Green
            cargo install --git "https://github.com/$Repo.git" --bin kiwi --force
            Write-Host "🎉 Kiwi installed via Cargo! Run 'kiwi' to test your network." -ForegroundColor Green
            exit 0
        }
        Write-Host "❌ Could not complete installation. Check https://github.com/$Repo/releases" -ForegroundColor Red
        exit 1
    }

    # Fail-closed SHA256 verification (unless explicitly overridden)
    try {
        Invoke-WebRequest -Uri $ShaUrl -OutFile $TempSha -UseBasicParsing
        $RawSha = (Get-Content -Path $TempSha -Raw).Trim()
        if ([string]::IsNullOrWhiteSpace($RawSha)) {
            throw "SHA256 checksum file is empty."
        }
        $ExpectedHash = ($RawSha -split '\s+')[0].ToLower()
        $ActualHash = (Get-FileHash -Path $TempZip -Algorithm SHA256).Hash.ToLower()
        if ($ExpectedHash -ne $ActualHash) {
            Write-Host "❌ SHA256 checksum mismatch for $ZipName!" -ForegroundColor Red
            Write-Host "   Expected: $ExpectedHash" -ForegroundColor Red
            Write-Host "   Actual:   $ActualHash" -ForegroundColor Red
            exit 1
        }
        Write-Host "🔒 SHA256 checksum verified." -ForegroundColor Green
    } catch {
        if ($env:KIWI_SKIP_CHECKSUM -eq "1") {
            Write-Host "⚠️  Could not verify SHA256 checksum; continuing because KIWI_SKIP_CHECKSUM=1." -ForegroundColor Yellow
        } else {
            Write-Host "❌ Could not verify SHA256 checksum from $ShaUrl." -ForegroundColor Red
            Write-Host "   Aborting for safety. Set `$env:KIWI_SKIP_CHECKSUM='1' only if you intentionally want to bypass verification." -ForegroundColor Red
            exit 1
        }
    }

    Write-Host "📦 Extracting $ZipName..." -ForegroundColor Yellow
    Expand-Archive -Path $TempZip -DestinationPath $TempExtract -Force

    $ExePath = Get-ChildItem -Path $TempExtract -Filter "kiwi.exe" -Recurse | Select-Object -First 1 -ExpandProperty FullName
    if (!$ExePath) {
        Write-Host "❌ Could not find kiwi.exe in extracted archive." -ForegroundColor Red
        exit 1
    }

    try {
        Copy-Item -Path $ExePath -Destination $ExeDest -Force
    } catch {
        Write-Host "❌ Failed to overwrite $ExeDest. Stop any running 'kiwi' process (e.g. kiwi --server) and re-run." -ForegroundColor Red
        exit 1
    }
} finally {
    Remove-Item -Path $TempRoot -Recurse -Force -ErrorAction SilentlyContinue
}

# Permanently add install directory to User PATH (null-safe & deduplicated)
$UserPath = [Environment]::GetEnvironmentVariable("PATH", "User")
$HasUserEntry = $false
if (![string]::IsNullOrWhiteSpace($UserPath)) {
    $HasUserEntry = ($UserPath -split ';' | Where-Object { $_.TrimEnd('\') -ieq $InstallDir }).Count -gt 0
}

if ([string]::IsNullOrWhiteSpace($UserPath)) {
    [Environment]::SetEnvironmentVariable("PATH", $InstallDir, "User")
    Write-Host "💡 Added $InstallDir permanently to your User PATH." -ForegroundColor Green
} elseif (!$HasUserEntry) {
    $NewUserPath = "$($UserPath.TrimEnd(';'));$InstallDir"
    [Environment]::SetEnvironmentVariable("PATH", $NewUserPath, "User")
    Write-Host "💡 Added $InstallDir permanently to your User PATH." -ForegroundColor Green
}

# Also expose in the current PowerShell session so 'kiwi' works immediately
$HasSessionEntry = $false
if (![string]::IsNullOrWhiteSpace($env:PATH)) {
    $HasSessionEntry = ($env:PATH -split ';' | Where-Object { $_.TrimEnd('\') -ieq $InstallDir }).Count -gt 0
}
if (!$HasSessionEntry) {
    $env:PATH = if ([string]::IsNullOrWhiteSpace($env:PATH)) {
        $InstallDir
    } else {
        "$($env:PATH.TrimEnd(';'));$InstallDir"
    }
}

$InstalledVersion = try { (& $ExeDest --version 2>$null).Trim() } catch { "kiwi" }

Write-Host ""
Write-Host "════════════════════════════════════════════════════════════════" -ForegroundColor Cyan
Write-Host "  🎉 Installed $InstalledVersion → $ExeDest" -ForegroundColor Green
Write-Host "  ⚡ Run 'kiwi' right now in this terminal to test your network!" -ForegroundColor Green
Write-Host "  💡 Tip: Best TrueColor UI in Windows Terminal (use 'kiwi --plain' in legacy cmd/conhost)." -ForegroundColor DarkGray
Write-Host "════════════════════════════════════════════════════════════════" -ForegroundColor Cyan
Write-Host ""
