# Removes Weavr's programs, its shortcut and its place on the PATH. It never ends a running core:
# terminals go on, and the file that runs stays until it is no longer used. Workspaces, settings and
# names of terminals are kept, and it says where.
#
# weavr.dev serves it as app-uninstall.ps1, and app.ps1 puts it beside the app. The same options
# from the environment as there. ASCII on purpose.
$ErrorActionPreference = "Stop"
$turkish = (Get-Culture).Name -like "tr*"
# $what takes the place of {0}: a path must not go through Unescape.
function Say($en, $tr, $what) { Write-Host ("Weavr: " + ($(if ($turkish) { [regex]::Unescape($tr) } else { $en }) -f $what)) }

$dir = if ($env:WEAVR_INSTALL_DIR) { $env:WEAVR_INSTALL_DIR.TrimEnd("\") } else { $PSScriptRoot }
$menu = if ($env:WEAVR_START_MENU) { $env:WEAVR_START_MENU } else { [Environment]::GetFolderPath("Programs") }
$pathKey = if ($env:WEAVR_TEST_KEY) { "$env:WEAVR_TEST_KEY\Environment" } else { "Environment" }
$appParent = if ($env:WEAVR_TEST_KEY) { $env:WEAVR_TEST_KEY } else { "Software\Microsoft\Windows\CurrentVersion\Uninstall" }
$appName = if ($env:WEAVR_TEST_KEY) { "Uninstall" } else { "Weavr" }

Remove-Item -LiteralPath (Join-Path $menu "Weavr.lnk") -Force -ErrorAction SilentlyContinue
$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($pathKey, $true)
if ($key) {
    $raw = [string]$key.GetValue("Path", "", [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    $kept = ($raw -split ";" | Where-Object { $_.Trim().TrimEnd("\") -ine $dir }) -join ";"
    if ($kept -ne $raw) { $key.SetValue("Path", $kept, $key.GetValueKind("Path")) }
    $key.Close()
}

# Only what the installer puts there, by name: the folder may hold something else.
$ours = "^(weavr|weavr-app|weavr-core)(\.old-\d+)?\.exe$|^(LICENSE|THIRD-PARTY\.txt|uninstall\.ps1)$"
$busy = @()
foreach ($file in Get-ChildItem -LiteralPath $dir | Where-Object { $_.Name -cmatch $ours }) {
    try { Remove-Item -LiteralPath $file.FullName -Force } catch { $busy += $file.Name }
}
if (-not (Get-ChildItem -LiteralPath $dir -Force)) { Remove-Item -LiteralPath $dir }

$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($appParent, $true)
if ($key) { $key.DeleteSubKeyTree($appName, $false); $key.Close() }
# The name under which Windows shows the app's messages; the app writes it when it runs.
$names = if ($env:WEAVR_TEST_KEY) { "$env:WEAVR_TEST_KEY\AppUserModelId" } else { "Software\Classes\AppUserModelId" }
$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($names, $true)
if ($key) { $key.DeleteSubKeyTree("dev.weavr.app", $false); $key.Close() }
# With which it starts when the person signs in, if they turned that on; one of a copy in another
# folder stays. Windows notes beside it whether they turned it off in its settings.
$starts, $notes = if ($env:WEAVR_TEST_KEY) { "$env:WEAVR_TEST_KEY\Run", "$env:WEAVR_TEST_KEY\StartupApproved\Run" }
    else { "Run", "Explorer\StartupApproved\Run" | ForEach-Object { "Software\Microsoft\Windows\CurrentVersion\$_" } }
$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($starts, $true)
if ($key) {
    if (([string]$key.GetValue("Weavr")).StartsWith("`"$dir\weavr-app.exe`"", [StringComparison]::OrdinalIgnoreCase)) {
        $key.DeleteValue("Weavr", $false)
        $note = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($notes, $true)
        if ($note) { $note.DeleteValue("Weavr", $false); $note.Close() }
    }
    $key.Close()
}

if ($busy) {
    Say "still running, so left where it is: {0}. Delete it when your terminals have ended." "h\u00e2l\u00e2 \u00e7al\u0131\u015ft\u0131\u011f\u0131 i\u00e7in yerinde kald\u0131: {0}. Terminallerin bitince silebilirsin." (($busy | ForEach-Object { "$dir\$_" }) -join ", ")
}
Say "removed. Your workspaces and settings are kept in {0}." "kald\u0131r\u0131ld\u0131. \u00c7al\u0131\u015fma alanlar\u0131n ve ayarlar\u0131n {0} i\u00e7inde duruyor." "%LOCALAPPDATA%\weavr\weavr\data"
