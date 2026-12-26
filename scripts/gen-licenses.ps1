<#
.SYNOPSIS
  Writes THIRD_PARTY_LICENSES.txt: every Rust crate Luxview links on Windows,
  with its license. Reports crates whose license is not clearly permissive.

.EXAMPLE
  .\scripts\gen-licenses.ps1
  .\scripts\gen-licenses.ps1 -Output dist\Luxview\THIRD_PARTY_LICENSES.txt
#>
param(
    [string]$Output = "THIRD_PARTY_LICENSES.txt",
    [switch]$Offline
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $cargoArgs = @("metadata", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc")
    if ($Offline) { $cargoArgs += "--offline" }
    $json = & cargo @cargoArgs | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw "cargo metadata failed" }

    $permissive = @(
        "MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib", "0BSD",
        "Unicode-3.0", "Unicode-DFS-2016", "CC0-1.0", "Unlicense", "BSL-1.0",
        "MIT-0", "Apache-2.0 WITH LLVM-exception", "NCSA", "OFL-1.1", "Ubuntu-font-1.0",
        "LicenseRef-UFL-1.0"
    )

    function Test-Permissive([string]$expression) {
        if ([string]::IsNullOrWhiteSpace($expression)) { return $false }
        $clean = $expression -replace "[()]", " " -replace "/", " OR "
        foreach ($alternative in ($clean -split "\s+OR\s+")) {
            $terms = $alternative -split "\s+AND\s+" | ForEach-Object { $_.Trim() } | Where-Object { $_ }
            $allOk = $true
            foreach ($term in $terms) {
                if ($permissive -notcontains $term) { $allOk = $false; break }
            }
            if ($allOk -and $terms) { return $true }
        }
        return $false
    }

    $used = $json.resolve.nodes | ForEach-Object { $_.id }
    $packages = $json.packages |
        Where-Object { $used -contains $_.id -and $_.name -ne "luxview" } |
        Sort-Object name, version

    $flagged = @()
    $lines = New-Object System.Collections.Generic.List[string]
    $lines.Add("Luxview third-party licenses")
    $lines.Add("============================")
    $lines.Add("")
    $lines.Add("Luxview itself is MIT licensed (see LICENSE).")
    $lines.Add("It is built from the Rust crates below. PDFium's own licenses are in the licenses folder.")
    $lines.Add("")
    foreach ($package in $packages) {
        $license = if ($package.license) { $package.license } else { "UNKNOWN (see $($package.license_file))" }
        $lines.Add(("{0} {1}" -f $package.name, $package.version))
        $lines.Add("    License: $license")
        if ($package.repository) { $lines.Add("    Source:  $($package.repository)") }
        $lines.Add("")
        if (-not (Test-Permissive $package.license)) { $flagged += $package }
    }
    Set-Content -Path $Output -Value $lines -Encoding UTF8

    Write-Host "Wrote $Output ($($packages.Count) crates)."
    if ($flagged.Count -gt 0) {
        Write-Warning "Crates whose license needs a manual look:"
        $flagged | ForEach-Object { Write-Warning ("  {0} {1}: {2}" -f $_.name, $_.version, $_.license) }
    } else {
        Write-Host "All crates are under permissive licenses."
    }
}
finally {
    Pop-Location
}


