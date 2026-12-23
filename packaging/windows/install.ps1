# Installs or updates Weavr for this person: the app and the core together, from the folder this
# file is in. Start it with install.cmd.
#
# Into %LOCALAPPDATA%\Programs\weavr, where the weavr command lives too. No administrator
# rights. Every file is checked against SHA256SUMS before anything changes.
#
# A program that runs cannot be replaced, but it can be renamed: a running core keeps going, with
# all its terminals, and the new one takes its place the next time it starts. If a step fails,
# what was there before is put back.
#
# Options for tests come from the environment:
#   WEAVR_INSTALL_DIR     where the programs go
#   WEAVR_START_MENU      where the shortcut goes
#   WEAVR_TEST_KEY        a key under HKCU used instead of the real ones for PATH and "Apps"
#   WEAVR_NO_MODIFY_PATH  1 leaves the person's PATH alone
#
# ASCII on purpose: Windows PowerShell would misread other bytes. Turkish is written with \u.
$ErrorActionPreference = "Stop"
$turkish = (Get-Culture).Name -like "tr*"
# $what takes the place of {0}: a path must not go through Unescape.
function Text($en, $tr, $what) { $(if ($turkish) { [regex]::Unescape($tr) } else { $en }) -f $what }
function Say($en, $tr, $what) { Write-Host ("Weavr: " + (Text $en $tr $what)) }
function Fail($en, $tr, $what) { throw ("Weavr: " + (Text $en $tr $what)) }

$from = $PSScriptRoot
$dir = if ($env:WEAVR_INSTALL_DIR) { $env:WEAVR_INSTALL_DIR.TrimEnd("\") } else { Join-Path $env:LOCALAPPDATA "Programs\weavr" }
$menu = if ($env:WEAVR_START_MENU) { $env:WEAVR_START_MENU } else { [Environment]::GetFolderPath("Programs") }
$pathKey = if ($env:WEAVR_TEST_KEY) { "$env:WEAVR_TEST_KEY\Environment" } else { "Environment" }
$appKey = if ($env:WEAVR_TEST_KEY) { "$env:WEAVR_TEST_KEY\Uninstall" } else { "Software\Microsoft\Windows\CurrentVersion\Uninstall\Weavr" }

function Get-Sha256($path) {
    $stream = [IO.File]::OpenRead($path)
    try { -join ([Security.Cryptography.SHA256]::Create().ComputeHash($stream) | ForEach-Object { $_.ToString("x2") }) } finally { $stream.Close() }
}

# ---- everything is checked first ----

$sums = @{}
# -cmatch: with Turkish settings, -match does not find an I between A and Z.
foreach ($line in [IO.File]::ReadAllLines("$from\SHA256SUMS")) {
    if ($line -cmatch "^([0-9a-f]{64})  ([A-Za-z0-9._-]+)$") { $sums[$Matches[2]] = $Matches[1] }
}
# The core first: neither the command nor the app ever finds an older core than its own.
$programs = @("weavr-core.exe", "weavr.exe", "weavr-app.exe")
$others = @("LICENSE", "THIRD-PARTY.txt", "uninstall.ps1")
$names = $programs + $others
foreach ($name in $names) {
    if (-not (Test-Path "$from\$name") -or (Get-Sha256 "$from\$name") -ne $sums[$name]) {
        Fail "{0} is damaged or missing; nothing was changed" "{0} bozuk ya da eksik; hi\u00e7bir \u015fey de\u011fi\u015fmedi" $name
    }
}

# ---- beside the old ones, then in their place ----

New-Item -ItemType Directory -Force $dir | Out-Null
# What an earlier update left goes, unless it still runs.
Get-ChildItem -LiteralPath $dir | Where-Object { $_.Name -cmatch "\.(old-\d+\.exe|new)$" } |
    ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue }
$stamp = [DateTime]::UtcNow.ToString("yyyyMMddHHmmssfff")
$done = New-Object System.Collections.ArrayList
try {
    foreach ($name in $names) { Copy-Item -LiteralPath "$from\$name" -Destination "$dir\$name.new" -Force }
    foreach ($name in $names) {
        $old = $null
        if (Test-Path -LiteralPath "$dir\$name") {
            $old = [IO.Path]::GetFileNameWithoutExtension($name) + ".old-$stamp.exe"
            Rename-Item -LiteralPath "$dir\$name" -NewName $old
        }
        [void]$done.Add(@{ name = $name; old = $old })
        Rename-Item -LiteralPath "$dir\$name.new" -NewName $name
    }
} catch {
    $why = $_
    $done.Reverse()
    foreach ($step in $done) {
        Remove-Item -LiteralPath "$dir\$($step.name)" -Force -ErrorAction SilentlyContinue
        if ($step.old) { Rename-Item -LiteralPath "$dir\$($step.old)" -NewName $step.name -ErrorAction SilentlyContinue }
    }
    foreach ($name in $names) { Remove-Item -LiteralPath "$dir\$name.new" -Force -ErrorAction SilentlyContinue }
    Fail "the update did not work and the version before is back: {0}" "g\u00fcncelleme olmad\u0131, \u00f6nceki s\u00fcr\u00fcm geri kondu: {0}" $why
}
Get-ChildItem -LiteralPath $dir -Filter "*.old-$stamp.exe" |
    ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue }

# ---- where a person finds it ----

New-Item -ItemType Directory -Force $menu | Out-Null
$link = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $menu "Weavr.lnk"))
$link.TargetPath = "$dir\weavr-app.exe"
$link.WorkingDirectory = $dir
$link.Save()

$version = [IO.File]::ReadAllText("$from\VERSION").Trim()
$key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($appKey)
$key.SetValue("DisplayName", "Weavr")
$key.SetValue("DisplayVersion", $version)
$key.SetValue("Publisher", "Weavr")
$key.SetValue("DisplayIcon", "$dir\weavr-app.exe")
$key.SetValue("InstallLocation", $dir)
$key.SetValue("UninstallString", "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$dir\uninstall.ps1`"")
$key.SetValue("NoModify", 1, "DWord")
$key.SetValue("NoRepair", 1, "DWord")
$key.Close()

if ($env:WEAVR_NO_MODIFY_PATH -ne "1") {
    # The raw value, so that %VARIABLES% in it stay as they are and keep their type.
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($pathKey)
    $raw = [string]$key.GetValue("Path", "", [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    if (-not ($raw -split ";" | Where-Object { $_.Trim().TrimEnd("\") -ieq $dir })) {
        $kind = if ($key.GetValueNames() -contains "Path") { $key.GetValueKind("Path") } else { [Microsoft.Win32.RegistryValueKind]::ExpandString }
        $key.SetValue("Path", $(if ($raw) { "$($raw.TrimEnd(';'));$dir" } else { $dir }), $kind)
        if (-not $env:WEAVR_TEST_KEY) {
            # Setting any variable tells running programs that the environment changed.
            [Environment]::SetEnvironmentVariable("WEAVR_INSTALLING", "1", "User")
            [Environment]::SetEnvironmentVariable("WEAVR_INSTALLING", $null, "User")
        }
    }
    $key.Close()
}

if (Get-ChildItem -LiteralPath $dir | Where-Object { $_.Name -cmatch "\.old-\d+\.exe$" }) {
    Say "what runs now keeps running with the version before; the new one is used at the next start." "\u015fu an \u00e7al\u0131\u015fanlar \u00f6nceki s\u00fcr\u00fcmle s\u00fcr\u00fcyor; yenisi bir sonraki a\u00e7\u0131l\u0131\u015fta kullan\u0131l\u0131r."
}
Say "version {0} is installed. Start it from the Start menu: Weavr" "s\u00fcr\u00fcm {0} kuruldu. Ba\u015flat men\u00fcs\u00fcnden a\u00e7: Weavr" $version
