# Tests app.ps1 the way people run it ("irm ... | iex") against a local web server, and
# uninstall.ps1. The programs are small stand-ins. Everything happens in a temporary folder and
# under a registry key of its own: neither the person's Weavr, PATH nor Start menu is touched.
#   powershell -NoProfile -ExecutionPolicy Bypass -File packaging\windows\test-app.ps1 [-Installer <weavr's install.ps1>]
# Without -Installer the one from weavr.dev is used, as app.ps1 does. Needs Python (web server).
param([string]$Installer)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
Add-Type -AssemblyName System.IO.Compression.FileSystem
$root = Join-Path ([IO.Path]::GetTempPath()) ("weavr-app-test-" + [Guid]::NewGuid().ToString("N"))
$testKey = "Software\weavr-app-test-" + [Guid]::NewGuid().ToString("N")
$serve = "$root\serve"; $dir = "$root\bin"; $menu = "$root\menu"; $releases = "$serve\releases"
$failures = 0
$script:said = ""
function Check($name, $ok) { if ($ok) { Write-Host "PASS $name" } else { Write-Host "FAIL $name`n$script:said"; $script:failures++ } }

function Get-Sha256($path) {
    $stream = [IO.File]::OpenRead($path)
    try { -join ([Security.Cryptography.SHA256]::Create().ComputeHash($stream) | ForEach-Object { $_.ToString("x2") }) } finally { $stream.Close() }
}

# A program that really runs, so that Windows holds its file. The words after it tell two versions apart.
function Write-Program($path, $words) {
    Copy-Item "$env:SystemRoot\System32\ping.exe" $path
    [IO.File]::AppendAllText($path, $words)
}
function Test-Holds($name, $words) { (Test-Path "$dir\$name.exe") -and [IO.File]::ReadAllText("$dir\$name.exe").EndsWith($words) }

# A release as weavr.dev has it: a zip and the list that names it.
function Write-Release($folder, $version, $programs, $sha256, $url) {
    New-Item -ItemType Directory -Force "$releases$folder\files" | Out-Null
    $stage = "$root\stage-" + [Guid]::NewGuid().ToString("N")
    New-Item -ItemType Directory $stage | Out-Null
    foreach ($name in $programs) { Write-Program "$stage\$name.exe" "$name $version" }
    $file = "$($programs[0])-$version-windows-x86_64.zip"
    if (Test-Path "$releases$folder\files\$file") { Remove-Item "$releases$folder\files\$file" }
    [IO.Compression.ZipFile]::CreateFromDirectory($stage, "$releases$folder\files\$file")
    if (-not $sha256) { $sha256 = Get-Sha256 "$releases$folder\files\$file" }
    if (-not $url) { $url = "$script:base/releases$($folder.Replace('\', '/'))/files/$file" }
    $list = @{ version = $version; commit = "test"; targets = @{ "windows-x86_64" = @{ url = $url; sha256 = $sha256 } } }
    [IO.File]::WriteAllText("$releases$folder\latest.json", ($list | ConvertTo-Json -Depth 5))
    # GitHub's half: the same SHA-256 under the tag of that version.
    if ($folder) { Set-AtGithub $version "$sha256  $file" } else {
        $there = "$releases\github\weavr-dev\weavr\releases\download\v$version"
        New-Item -ItemType Directory -Force $there | Out-Null
        [IO.File]::WriteAllText("$there\SHA256SUMS", "$sha256  $file`n")
    }
}
function Set-AtGithub($version, $text) {
    $there = "$releases\github\weavr-dev\weavr-app\releases\download\app-$version"
    New-Item -ItemType Directory -Force $there | Out-Null
    $sum = "$there\weavr-app-$version-windows-x86_64.zip.sha256"
    if ($text) { [IO.File]::WriteAllText($sum, "$text`n") } else { Remove-Item $sum }
}
function Write-Core($version) { Write-Release "" $version @("weavr", "weavr-core") }
function Write-App($version, $sha256, $url) { Write-Release "\app" $version @("weavr-app") $sha256 $url }

$common = @{ WEAVR_INSTALL_DIR = $dir; WEAVR_START_MENU = $menu; WEAVR_TEST_KEY = $testKey; WEAVR_TEST_ENV_KEY = "$testKey\Environment" }
# A PowerShell of its own, like a person's window.
function Invoke-It($vars, $command) {
    $set = ($vars.GetEnumerator() | ForEach-Object { "`$env:$($_.Key) = '$($_.Value)'" }) -join "; "
    # Failures are reported on the error stream; here that is output, not a stop.
    $saved = $ErrorActionPreference; $ErrorActionPreference = "Continue"
    try { $script:said = & powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "$set; $command" 2>&1 | Out-String }
    finally { $ErrorActionPreference = $saved }
    $script:code = $LASTEXITCODE
}
function Install-It($from = "$base/releases") { Invoke-It ($common + @{ WEAVR_RELEASES_URL = $from }) "irm $base/app.ps1 | iex" }

function Get-TestPath { $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$testKey\Environment"); if ($k) { [string]$k.GetValue("Path", "", "DoNotExpandEnvironmentNames"); $k.Close() } }
function Get-Entry { $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$testKey\Uninstall"); if ($k) { $k.GetValue("DisplayVersion"); $k.Close() } }

$port = Get-Random -Minimum 20000 -Maximum 40000
$script:base = "http://127.0.0.1:$port"
New-Item -ItemType Directory -Force "$releases\app" | Out-Null
Copy-Item "$PSScriptRoot\app.ps1" $serve
Copy-Item "$PSScriptRoot\uninstall.ps1" "$serve\app-uninstall.ps1"
if ($Installer) { Copy-Item $Installer "$serve\install.ps1" }
else { Invoke-WebRequest -UseBasicParsing "https://weavr.dev/install.ps1" -OutFile "$serve\install.ps1" }

$server = Start-Process -FilePath python -ArgumentList @("-m", "http.server", $port, "--bind", "127.0.0.1", "--directory", $serve) -PassThru -WindowStyle Hidden
$running = @()
try {
    $deadline = (Get-Date).AddSeconds(60)
    while ($true) {
        try { $null = Invoke-WebRequest -UseBasicParsing -TimeoutSec 5 "$base/app.ps1"; break } catch {
            if ($server.HasExited) { throw "the test's web server ended with code $($server.ExitCode)" }
            if ((Get-Date) -gt $deadline) { throw "the test's web server does not answer: $_" }
            Start-Sleep -Milliseconds 200
        }
    }
    $k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$testKey\Environment"); $k.SetValue("Path", "%USERPROFILE%\tools", "ExpandString"); $k.Close()

    # ---- what must not be installed, on a computer without Weavr ----

    Write-Core "1.0.0"
    Install-It
    Check "without a release of the app nothing is installed" ($said -match "latest\.json" -and -not (Test-Path $dir))
    Write-App "1.0.0" ("0" * 64)
    Install-It
    Check "a damaged app installs nothing, not even the service" ($said -match "checksum|toplam" -and -not (Test-Path $dir))
    # Whole by the site's own list, but GitHub knows another file, or none.
    Write-App "1.0.0"
    foreach ($other in "$("3" * 64)  weavr-app-1.0.0-windows-x86_64.zip", "$("3" * 64)  another.zip", "") {
        Set-AtGithub "1.0.0" $other
        Install-It
        Check "what GitHub does not name so is not installed ($(if ($other) { $other.Substring(60) } else { "nothing there" }))" ($said -match "GitHub" -and -not (Test-Path $dir))
    }
    Write-App "1.0.0" $null "http://example.com/weavr-app.zip"
    Install-It
    Check "a list that points to plain HTTP is refused" ($said -match "HTTPS" -and -not (Test-Path $dir))
    Install-It "http://example.com/releases"
    Check "so are releases from there" ($said -match "HTTPS" -and -not (Test-Path $dir))
    Check "nothing half done is left" (-not (Get-Entry) -and -not (Test-Path "$menu\Weavr.lnk"))

    # ---- install, and again ----

    # The list names the file at GitHub, and nobody answers there.
    Write-App "1.0.0" $null "$base/releases/nowhere/weavr-app-1.0.0-windows-x86_64.zip"
    Install-It
    Check "then the copy beside the list is taken" ($said -match "$base/releases/app/files/weavr-app-1\.0\.0-" -and (Test-Holds "weavr-app" "weavr-app 1.0.0"))

    Write-App "1.0.0"
    Install-It
    Check "service, command and app are installed together" ((Test-Holds "weavr-core" "weavr-core 1.0.0") -and (Test-Holds "weavr" "weavr 1.0.0") -and (Test-Holds "weavr-app" "weavr-app 1.0.0"))
    Check "it is in the Start menu and among the apps" ((Test-Path "$menu\Weavr.lnk") -and (Get-Entry) -eq "1.0.0")
    Check "it says how to open it, and readably" ($said -match "(terminal|weavr yaz)\.\s*$" -and ([regex]::Matches($said, "done\.|tamam\.")).Count -eq 1 -and $said -match "Start menu|Ba.lat men" -and $said -cnotmatch "\\u[0-9a-f]{4}|\{0\}")
    Check "the entries are named before anything changes" (($said -split "installing weavr|kuruluyor")[0] -match "installed apps|y\S+kl\S+ uygulamalar") $said
    Check "PATH got one more place and kept the rest as written" ((Get-TestPath) -eq "%USERPROFILE%\tools;$dir")

    $running = @("weavr-core", "weavr-app" | ForEach-Object { Start-Process "$dir\$_.exe" "-t 127.0.0.1" -WindowStyle Hidden -PassThru })
    Write-Core "1.1.0"; Write-App "1.2.0"
    Install-It
    Check "all are updated while service and app run" ((Test-Holds "weavr-core" "weavr-core 1.1.0") -and (Test-Holds "weavr" "weavr 1.1.0") -and (Test-Holds "weavr-app" "weavr-app 1.2.0") -and (Get-Entry) -eq "1.2.0")
    Check "neither was ended" (-not ($running | Where-Object { $_.HasExited }))
    Check "PATH has the place once" ((Get-TestPath) -eq "%USERPROFILE%\tools;$dir")

    # ---- a step that fails ----

    Write-App "1.3.0"
    $held = [IO.File]::Open("$dir\weavr-app.exe", "Open", "Read", "Read")
    try { Install-It } finally { $held.Close() }
    Check "an app that cannot be replaced stays" ((Test-Holds "weavr-app" "weavr-app 1.2.0") -and (Get-Entry) -eq "1.2.0" -and -not (Get-ChildItem $dir -Filter "*.new-*"))
    # A computer that lets no new app start, as a virus scanner or a rule of a company does. The
    # rule here is one of the folder; the service and the command got in before it.
    $before = "function Copy-Item { Microsoft.PowerShell.Management\Copy-Item @args; if ([string]`$args -like '*weavr-app.new-*') { icacls.exe (Get-ChildItem '$dir' -Filter 'weavr-app.new-*').FullName /deny '*S-1-1-0:(X)' /Q | Out-Null } }"
    Invoke-It ($common + @{ WEAVR_RELEASES_URL = "$base/releases" }) "$before; irm $base/app.ps1 | iex"
    Check "an app Windows does not let start replaces none" ((Test-Holds "weavr-app" "weavr-app 1.2.0") -and (Get-Entry) -eq "1.2.0" -and -not (Get-ChildItem $dir -Filter "*.new-*"))
    Check "and it is said what stopped it and what helps" ($said -match "weavr-app\.exe" -and $said -match "antivirus|vir\S+s program" -and $said.Replace("`r`n", "").Contains($dir) -and $said -notmatch "\{0\}|\\u0")
    Get-ChildItem $dir -Filter "weavr-app.old-*.exe" | Remove-Item -Force -ErrorAction SilentlyContinue
    Rename-Item "$dir\weavr-app.exe" "weavr-app.old-9.exe"
    Write-App "1.3.0" ("0" * 64)
    Install-It
    Check "an app that an earlier run left aside comes back" (Test-Holds "weavr-app" "weavr-app 1.2.0")

    # ---- uninstalling ----

    # The app writes this one when it runs, so that Windows shows its messages under its name.
    foreach ($app in "dev.weavr.app", "org.example.other") { [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$testKey\AppUserModelId\$app").Close() }
    # The app writes this one when its owner wants it to start with the computer; Windows notes its own.
    foreach ($where in "Run", "StartupApproved\Run") {
        $k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$testKey\$where")
        foreach ($name in "Weavr", "Other") { $k.SetValue($name, "`"$dir\weavr-app.exe`" --service") }
        $k.Close()
    }
    function Get-Starts($where) { $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$testKey\$where"); ($k.GetValueNames() | Sort-Object) -join ","; $k.Close() }
    [IO.File]::WriteAllText("$dir\mine.txt", "a file of the person")
    Invoke-It $common "& '$dir\uninstall.ps1'"
    Check "uninstalling takes the app, the shortcut, the entry and the PATH" (-not (Test-Path "$dir\weavr-app.exe") -and -not (Test-Path "$menu\Weavr.lnk") -and -not (Get-Entry) -and (Get-TestPath) -eq "%USERPROFILE%\tools")
    $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$testKey\AppUserModelId"); $left = $k.GetSubKeyNames() -join ","; $k.Close()
    Check "it takes the app's name for messages, and no other program's" ($left -eq "org.example.other")
    Check "nothing of it starts with the computer any more, and what others have there does" ((Get-Starts "Run") -eq "Other" -and (Get-Starts "StartupApproved\Run") -eq "Other")
    $k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$testKey\Run"); $k.SetValue("Weavr", "`"C:\Tools\weavr\weavr-app.exe`""); $k.Close()
    Copy-Item "$PSScriptRoot\uninstall.ps1" "$dir\uninstall.ps1"
    Invoke-It $common "& '$dir\uninstall.ps1'"
    Check "the entry of a copy in another folder stays" ((Get-Starts "Run") -eq "Other,Weavr")
    Check "it says where workspaces and settings are" ($said.Replace("`r`n", "") -match "%LOCALAPPDATA%\\weavr\\weavr\\data")
    Check "it says which file still runs" ($code -eq 0 -and $said -match "weavr-core\.old-\d+\.exe")
    Check "it neither ends the service nor deletes other files" (-not $running[0].HasExited -and (Test-Path "$dir\mine.txt"))
} finally {
    # With its children: where python is only a launcher, the server is one of them.
    foreach ($p in $running + $server) { if ($p -and -not $p.HasExited) { taskkill.exe /PID $p.Id /T /F | Out-Null; $p.WaitForExit() } }
    [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree($testKey, $false)
    Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue
}
if ($failures) { Write-Host "$failures failed"; exit 1 }
Write-Host "all passed"
