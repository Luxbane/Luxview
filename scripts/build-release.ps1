<#
.SYNOPSIS
  Builds Luxview in release mode and assembles dist\Luxview, the portable zip,
  and (if Inno Setup is installed) the installer.

.EXAMPLE
  .\scripts\build-release.ps1
#>
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
    Write-Host "Luxview $version"

    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

    $pdfium = "third_party\pdfium\pdfium.dll"
    if (-not (Test-Path $pdfium)) { throw "Missing $pdfium" }

    $app = "dist\Luxview"
    if (Test-Path $app) { Remove-Item $app -Recurse -Force }
    New-Item -ItemType Directory -Path $app | Out-Null

    Copy-Item "target\release\luxview.exe" "$app\Luxview.exe"
    Copy-Item $pdfium "$app\pdfium.dll"
    Copy-Item "LICENSE" "$app\LICENSE.txt"
    Copy-Item "README.md" "$app\README.md"
    Copy-Item "licenses" "$app\licenses" -Recurse

    & "$PSScriptRoot\gen-licenses.ps1" -Output "$app\THIRD_PARTY_LICENSES.txt"

    $zip = "dist\Luxview-$version-portable.zip"
    if (Test-Path $zip) { Remove-Item $zip }
    Compress-Archive -Path "$app\*" -DestinationPath $zip
    Write-Host "Portable zip: $zip"

    $iscc = @(
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    ) | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $iscc) {
        $found = Get-Command ISCC.exe -ErrorAction SilentlyContinue
        if ($found) { $iscc = $found.Source }
    }

    if ($iscc) {
        & $iscc "/DAppVersion=$version" "installer\luxview.iss"
        if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed" }
        Write-Host "Installer: dist\Luxview-Setup-$version.exe"
    } else {
        Write-Warning "Inno Setup not found, so no installer was built. Install it (free, jrsoftware.org) and run this script again."
    }
}
finally {
    Pop-Location
}
