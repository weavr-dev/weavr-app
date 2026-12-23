# Tests install.ps1 and uninstall.ps1 with small stand-ins for the programs, in a folder of its
# own: nothing of the person's is touched, neither their Weavr, PATH nor Start menu.
#   powershell -NoProfile -ExecutionPolicy Bypass -File packaging\windows\test-install.ps1
$ErrorActionPreference = "Stop"
$root = Join-Path ([IO.Path]::GetTempPath()) ("weavr-app-install-" + [Guid]::NewGuid().ToString("N"))
$testKey = "Software\weavr-app-test-" + [Guid]::NewGuid().ToString("N")
$package = "$root\package"; $dir = "$root\bin"; $menu = "$root\menu"
$failures = 0
function Check($name, $ok) { if ($ok) { Write-Host "PASS $name" } else { Write-Host "FAIL $name`n$script:said"; $script:failures++ } }

# A program that really runs, so that Windows holds its file. The words after it tell two versions apart.
function Write-Program($path, $words) {
    Copy-Item "$env:SystemRoot\System32\ping.exe" $path
    [IO.File]::AppendAllText($path, $words)
}
function Test-Holds($path, $words) { (Test-Path $path) -and [IO.File]::ReadAllText($path).EndsWith($words) }

function Write-Package($version) {
    if (Test-Path $package) { Remove-Item -Recurse -Force $package }
    New-Item -ItemType Directory -Force $package | Out-Null
    Write-Program "$package\weavr-core.exe" "core $version"
    Write-Program "$package\weavr.exe" "command $version"
    Write-Program "$package\weavr-app.exe" "app $version"
    [IO.File]::WriteAllText("$package\LICENSE", "licence")
    [IO.File]::WriteAllText("$package\THIRD-PARTY.txt", "parts")
    [IO.File]::WriteAllText("$package\VERSION", $version)
    Copy-Item "$PSScriptRoot\install.ps1", "$PSScriptRoot\uninstall.ps1" $package
    $sums = foreach ($f in Get-ChildItem $package) {
        $hash = -join ([Security.Cryptography.SHA256]::Create().ComputeHash([IO.File]::ReadAllBytes($f.FullName)) | ForEach-Object { $_.ToString("x2") })
        "$hash  $($f.Name)"
    }
    [IO.File]::WriteAllText("$package\SHA256SUMS", ($sums -join "`n"))
}

function Invoke-Script($file) {
    $env:WEAVR_INSTALL_DIR = $dir; $env:WEAVR_START_MENU = $menu; $env:WEAVR_TEST_KEY = $testKey
    $saved = $ErrorActionPreference; $ErrorActionPreference = "Continue"
    try { $out = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $file 2>&1 | Out-String }
    finally { $ErrorActionPreference = $saved; Remove-Item Env:WEAVR_INSTALL_DIR, Env:WEAVR_START_MENU, Env:WEAVR_TEST_KEY }
    $script:code = $LASTEXITCODE
    $script:said = $out
}
function Get-TestPath { $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$testKey\Environment"); if ($k) { [string]$k.GetValue("Path", "", "DoNotExpandEnvironmentNames"); $k.Close() } }
function Get-Entry { $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$testKey\Uninstall"); if ($k) { $k.GetValue("DisplayVersion"); $k.Close() } }

$running = $null
try {
    $k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$testKey\Environment"); $k.SetValue("Path", "%USERPROFILE%\tools", "ExpandString"); $k.Close()

    Write-Package "1.0.0"
    Invoke-Script "$package\install.ps1"
    Check "app and core are installed together" ((Test-Holds "$dir\weavr-core.exe" "core 1.0.0") -and (Test-Holds "$dir\weavr-app.exe" "app 1.0.0"))
    Check "it is in the Start menu and among the apps" ((Test-Path "$menu\Weavr.lnk") -and (Get-Entry) -eq "1.0.0")
    Check "PATH got one more place and kept the rest as written" ((Get-TestPath) -eq "%USERPROFILE%\tools;$dir")

    $running = Start-Process "$dir\weavr-core.exe" "-t 127.0.0.1" -WindowStyle Hidden -PassThru
    Write-Package "1.1.0"
    Invoke-Script "$package\install.ps1"
    Check "all are updated while the core runs" ((Test-Holds "$dir\weavr.exe" "command 1.1.0") -and (Test-Holds "$dir\weavr-core.exe" "core 1.1.0") -and (Test-Holds "$dir\weavr-app.exe" "app 1.1.0"))
    Check "the running core was not ended" (-not $running.HasExited)
    Check "PATH has the place once" ((Get-TestPath) -eq "%USERPROFILE%\tools;$dir")
    Check "only the file that runs is left of the version before" (@(Get-ChildItem $dir -Filter "*.old-*").Count -eq 1)

    Write-Package "1.2.0"
    [IO.File]::AppendAllText("$package\weavr-app.exe", "changed")
    Invoke-Script "$package\install.ps1"
    Check "a damaged package changes nothing" ($code -ne 0 -and (Test-Holds "$dir\weavr-core.exe" "core 1.1.0") -and (Test-Holds "$dir\weavr-app.exe" "app 1.1.0"))

    # Somebody holds the app's file so that it cannot even be renamed: the core goes back too.
    Write-Package "1.3.0"
    $held = [IO.File]::Open("$dir\weavr-app.exe", "Open", "Read", "Read")
    try { Invoke-Script "$package\install.ps1" } finally { $held.Close() }
    Check "a step that fails puts both back" ($code -ne 0 -and (Test-Holds "$dir\weavr-core.exe" "core 1.1.0") -and (Test-Holds "$dir\weavr-app.exe" "app 1.1.0"))
    Check "and says so, with the reason" ($said -match "geri kondu|is back" -and $said -notmatch "Unescape")
    Check "nothing half done is left" (-not (Get-ChildItem $dir -Filter "*.new"))

    # The app writes this one when it runs, so that Windows shows its messages under its name.
    foreach ($app in "dev.weavr.app", "org.example.other") { [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$testKey\AppUserModelId\$app").Close() }
    [IO.File]::WriteAllText("$dir\mine.txt", "a file of the person")
    Invoke-Script "$dir\uninstall.ps1"
    Check "uninstalling takes the app, the shortcut, the entry and the PATH" (-not (Test-Path "$dir\weavr-app.exe") -and -not (Test-Path "$menu\Weavr.lnk") -and -not (Get-Entry) -and (Get-TestPath) -eq "%USERPROFILE%\tools")
    $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$testKey\AppUserModelId"); $left = $k.GetSubKeyNames() -join ","; $k.Close()
    Check "it takes the app's name for messages, and no other program's" ($left -eq "org.example.other")
    Check "it says which file still runs" ($code -eq 0 -and $said -match "weavr-core\.old-\d+\.exe")
    Check "it neither ends the core nor deletes other files" (-not $running.HasExited -and (Test-Path "$dir\mine.txt"))
} finally {
    if ($running -and -not $running.HasExited) { Stop-Process -Id $running.Id -Force; $running.WaitForExit() }
    [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree($testKey, $false)
    Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue
}
if ($failures) { Write-Host "$failures failed"; exit 1 }
Write-Host "all passed"
