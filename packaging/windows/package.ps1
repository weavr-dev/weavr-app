# Puts the app and a core into one package a person can install.
#   powershell -File packaging\windows\package.ps1 -App <weavr-app.exe> -Core <folder with weavr-core.exe and weavr.exe> -Notices <THIRD-PARTY.txt> [-Out dist]
param(
    [Parameter(Mandatory = $true)][string]$App,
    [Parameter(Mandatory = $true)][string]$Core,
    [Parameter(Mandatory = $true)][string]$Notices,
    [string]$Out = "dist"
)
$ErrorActionPreference = "Stop"
$root = Split-Path (Split-Path $PSScriptRoot)
$version = [regex]::Match([IO.File]::ReadAllText("$root\Cargo.toml"), '(?m)^version = "([^"]+)"').Groups[1].Value
$name = "weavr-app-$version-windows-x86_64"
$stage = Join-Path (New-Item -ItemType Directory -Force $Out).FullName $name
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory $stage | Out-Null

Copy-Item $App "$stage\weavr-app.exe"
foreach ($file in "weavr-core.exe", "weavr.exe") { Copy-Item "$Core\$file" "$stage\$file" }
Copy-Item $Notices "$stage\THIRD-PARTY.txt"
Copy-Item "$root\LICENSE" $stage
foreach ($file in "install.ps1", "install.cmd", "uninstall.ps1") { Copy-Item "$PSScriptRoot\$file" $stage }
[IO.File]::WriteAllText("$stage\VERSION", "$version`n")

$sums = foreach ($file in Get-ChildItem $stage | Where-Object { $_.Name -notin "SHA256SUMS", "install.cmd" }) {
    $stream = [IO.File]::OpenRead($file.FullName)
    try { $hash = -join ([Security.Cryptography.SHA256]::Create().ComputeHash($stream) | ForEach-Object { $_.ToString("x2") }) } finally { $stream.Close() }
    "$hash  $($file.Name)"
}
[IO.File]::WriteAllText("$stage\SHA256SUMS", ($sums -join "`n") + "`n")

Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = "$stage.zip"
if (Test-Path $zip) { Remove-Item $zip }
[IO.Compression.ZipFile]::CreateFromDirectory($stage, $zip)
Write-Host "$zip ($([Math]::Round((Get-Item $zip).Length / 1MB, 1)) MB)"
