param(
    [string]$Version = "0.4.8",
    [string]$BinaryPath = (Join-Path $PSScriptRoot "..\target\release\aegis.exe"),
    [string]$OutputDir = (Join-Path $PSScriptRoot "..\dist")
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

if (!(Test-Path -LiteralPath $BinaryPath -PathType Leaf)) {
    throw "Binary not found: $BinaryPath. Run 'cargo build --locked --release' first."
}

$stage = Join-Path $OutputDir "Aegis-$Version-Windows-x64-Portable"
if (Test-Path -LiteralPath $stage) {
    Remove-Item -LiteralPath $stage -Recurse -Force
}
New-Item -ItemType Directory -Path $stage -Force | Out-Null

Copy-Item -LiteralPath $BinaryPath -Destination (Join-Path $stage "aegis.exe")
$loader = Join-Path $root "WebView2Loader.dll"
if (Test-Path -LiteralPath $loader -PathType Leaf) {
    Copy-Item -LiteralPath $loader -Destination (Join-Path $stage "WebView2Loader.dll")
}
foreach ($file in @("Browser-Native-Host.json", "Connect-Browser.cmd", "Connect-Browser.ps1", "README.md")) {
    Copy-Item -LiteralPath (Join-Path $root $file) -Destination (Join-Path $stage $file)
}
Copy-Item -LiteralPath (Join-Path $root "extension") -Destination (Join-Path $stage "extension") -Recurse

# Marker file enables portable storage in .\data\vault.aegis next to aegis.exe
[IO.File]::WriteAllText((Join-Path $stage ".portable"), "portable`n", [Text.UTF8Encoding]::new($false))

New-Item -ItemType Directory -Path $OutputDir -Force | Out-Null
$zipPath = Join-Path $OutputDir "Aegis-$Version-Windows-x64-Portable.zip"
if (Test-Path -LiteralPath $zipPath) {
    Remove-Item -LiteralPath $zipPath -Force
}
Compress-Archive -Path "$stage\*" -DestinationPath $zipPath -CompressionLevel Optimal
Remove-Item -LiteralPath $stage -Recurse -Force
Write-Output "Created portable archive: $zipPath"
