#Requires -Version 5.1
<#
.SYNOPSIS
  Install Murmur from the latest GitHub release.

.DESCRIPTION
  Downloads Murmur-Windows-Setup.exe and SHA256SUMS.txt from
  github.com/PedroNascimento09/murmur, checks the SHA-256 before
  it installs anything, then runs the installer.

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File install.ps1
#>
[CmdletBinding()]
param([string]$Version = "")

$ErrorActionPreference = "Stop"
$Repo = "PedroNascimento09/murmur"
$InstallerName = "Murmur-Windows-Setup.exe"
$ChecksumsName = "SHA256SUMS.txt"

$tag = if ($Version) { "v$Version" } else { "latest" }
$releaseUrl = "https://api.github.com/repos/$Repo/releases/$tag"
$release = Invoke-RestMethod -Uri $releaseUrl -Headers @{ "User-Agent" = "murmur-install" }

$installer = $release.assets | Where-Object { $_.name -eq $InstallerName } | Select-Object -First 1
$checksums = $release.assets | Where-Object { $_.name -eq $ChecksumsName } | Select-Object -First 1
if (-not $installer -or -not $checksums) {
  throw "Release $($release.tag_name) does not have $InstallerName and $ChecksumsName."
}

$folder = Join-Path $env:TEMP "murmur-install"
New-Item -ItemType Directory -Force -Path $folder | Out-Null
$setupPath = Join-Path $folder $InstallerName
$sumsPath = Join-Path $folder $ChecksumsName

Write-Host "Downloading $($release.tag_name)..."
Invoke-WebRequest -UseBasicParsing -Uri $installer.browser_download_url -OutFile $setupPath
Invoke-WebRequest -UseBasicParsing -Uri $checksums.browser_download_url -OutFile $sumsPath

$line = Get-Content -Path $sumsPath | Where-Object { $_ -match [regex]::Escape($InstallerName) } | Select-Object -First 1
if (-not $line) { throw "The checksum list does not name $InstallerName." }
$expected = ($line -split '\s+')[0].ToLowerInvariant()
$actual = (Get-FileHash -Path $setupPath -Algorithm SHA256).Hash.ToLowerInvariant()
if ($actual -ne $expected) {
  throw "SHA-256 does not match. The download was corrupted. Nothing was installed."
}
Write-Host "SHA-256 OK. Running the installer..."

$process = Start-Process -FilePath $setupPath -Wait -PassThru
if ($process.ExitCode -ne 0) { throw "The installer exited with code $($process.ExitCode)." }
Write-Host "Murmur $($release.tag_name) is installed. Open it from the Start menu."
