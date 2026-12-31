# Installs Weavr with its desktop app on Windows:
#
#   powershell -c "irm https://weavr.dev/app.ps1 | iex"
#
# The local service and the weavr command are installed by weavr.dev's install.ps1, which this
# runs; the app is put beside them, into %LOCALAPPDATA%\Programs\weavr, with an entry in the
# Start menu and in the list of installed apps. No administrator rights, no change to the
# execution policy. The app is downloaded and checked against the SHA-256 in its release list
# before anything changes. Running it again updates all of it; what runs keeps running.
#
# "irm | iex" passes no arguments, so options come from the environment. Those of install.ps1
# hold here too; WEAVR_VERSION is about the service and the command, the app is always the latest.
#   WEAVR_INSTALL_DIR     where the programs go
#   WEAVR_NO_MODIFY_PATH  1 leaves the user's PATH alone
#   WEAVR_NO_AUTO_UPDATE  1 turns off the daily look for new versions, also of the app
#   WEAVR_RELEASES_URL    where releases come from (tests); the scripts are looked for beside it
#   WEAVR_START_MENU      where the shortcut goes (tests)
#   WEAVR_TEST_KEY        a registry key under HKCU used for the list of apps (tests)
#
# This file is ASCII on purpose: without a charset from the server, Windows PowerShell would
# misread other bytes. Turkish messages are written with \u escapes and decoded when shown.

# Its own scope: under "irm | iex" it would otherwise set the caller's variables.
& {
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

$turkish = (Get-Culture).Name -like "tr*"
# $what takes the place of {0} and {1}: a path must not go through Unescape.
function Text($en, $tr, $what) { $(if ($turkish) { [regex]::Unescape($tr) } else { $en }) -f $what }
function Say($en, $tr, $what) { Write-Host ("weavr: " + (Text $en $tr $what)) }
# throw, not exit: under "irm | iex", exit would close the person's window.
function Fail($en, $tr, $what) { throw ("weavr: " + (Text $en $tr $what)) }

$releases = if ($env:WEAVR_RELEASES_URL) { $env:WEAVR_RELEASES_URL.TrimEnd("/") } else { "https://weavr.dev/releases" }
if (-not ($releases -match "^https://" -or $releases -match "^http://(127\.0\.0\.1|localhost)(:\d+)?(/|$)")) {
    Fail "downloads must use HTTPS: {0}" "indirme HTTPS ile yap\u0131lmal\u0131: {0}" $releases
}
$site = $releases -replace "/releases$", ""
$dir = if ($env:WEAVR_INSTALL_DIR) { $env:WEAVR_INSTALL_DIR.TrimEnd("\") } else { Join-Path $env:LOCALAPPDATA "Programs\weavr" }
$menu = if ($env:WEAVR_START_MENU) { $env:WEAVR_START_MENU } else { [Environment]::GetFolderPath("Programs") }
$appKey = if ($env:WEAVR_TEST_KEY) { "$env:WEAVR_TEST_KEY\Uninstall" } else { "Software\Microsoft\Windows\CurrentVersion\Uninstall\Weavr" }
$target = "windows-x86_64"

function Get-Url($url, $file) {
    # Windows' own curl.exe when there is one (Windows 10 1803 or newer); PowerShell otherwise.
    $curl = Join-Path $env:SystemRoot "System32\curl.exe"
    if (Test-Path $curl) {
        & $curl -fsSL --connect-timeout 20 $url -o $file
        if ($LASTEXITCODE) { Fail "cannot download {0}" "{0} indirilemedi" $url }
    } else {
        try { Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $file }
        catch { Fail "cannot download {0}" "{0} indirilemedi" $url }
    }
}

# What an address answers goes into a file; the number of the answer is returned, 0 for none.
function Get-Answer($url, $file) {
    $curl = Join-Path $env:SystemRoot "System32\curl.exe"
    if (Test-Path $curl) { return [int](& $curl -sL --connect-timeout 20 --max-time 40 -w "%{http_code}" $url -o $file) }
    try { Invoke-WebRequest -UseBasicParsing -TimeoutSec 40 -Uri $url -OutFile $file; return 200 }
    catch { if ($_.Exception.Response) { return [int]$_.Exception.Response.StatusCode } else { return 0 } }
}

# As in install.ps1: starts a new program once, before it takes the place of one that works. If
# Windows or a virus scanner does not let it start, who did is looked up in what Windows wrote
# down, so that the person knows where to go. Weavr itself makes no exception anywhere.
function Test-Program($file, $keptEn, $keptTr) {
    $ask = New-Object Diagnostics.ProcessStartInfo $file, "--version"
    $ask.UseShellExecute = $false; $ask.RedirectStandardOutput = $true; $ask.CreateNoWindow = $true
    $since = (Get-Date).AddSeconds(-1); $ran = $null; $why = "?"
    # A scanner that has only just seen the file may hold it for a moment.
    foreach ($try in 1..3) {
        try { $ran = [Diagnostics.Process]::Start($ask); break }
        catch { $why = $_.Exception.GetBaseException().Message; if ($try -lt 3) { Start-Sleep -Seconds 1 } }
    }
    if ($ran) {
        $said = $ran.StandardOutput.ReadToEndAsync()
        if (-not $ran.WaitForExit(60000)) { $ran.Kill(); $why = "60 s" }
        # Negative: Windows ended it (0xC0000005 and the like).
        elseif ($ran.ExitCode -lt 0) { $why = "0x{0:X8}" -f $ran.ExitCode }
        else { return ($said.Result.Trim() -split "\s*\n") -join " " }
    }
    $leaf = Split-Path -Leaf $file
    $found = foreach ($log in @{ "Microsoft-Windows-Windows Defender/Operational" = 1116, 1117, 1121; "Microsoft-Windows-CodeIntegrity/Operational" = 3077; "Microsoft-Windows-AppLocker/EXE and DLL" = 8004 }.GetEnumerator()) {
        try { Get-WinEvent -FilterHashtable @{ LogName = $log.Key; Id = $log.Value; StartTime = $since } -ErrorAction Stop | Where-Object { "$($_.Message)".Contains($leaf) } } catch { }
    }
    $ids = @($found | ForEach-Object { $_.Id })
    $name = ($leaf -replace "\.new-\d+", "")
    $head = Text "Windows did not let {0} start: {1}" "Windows, {0} program\u0131n\u0131 ba\u015flatmad\u0131: {1}" @($name, $why)
    $what = if ($ids -contains 1116 -or $ids -contains 1117) {
        Text "Microsoft Defender takes it for malware; Windows Security > Protection history says for which. That can be a mistake, but do not allow it before you have asked us." "Microsoft Defender onu zararl\u0131 yaz\u0131l\u0131m san\u0131yor; hangisi oldu\u011fu Windows G\u00fcvenli\u011fi > Koruma ge\u00e7mi\u015fi sayfas\u0131nda yazar. Bu bir yanl\u0131\u015fl\u0131k olabilir ama bize sormadan izin verme."
    } elseif ($ids -contains 1121) {
        Text "Microsoft Defender stopped it by a rule against programs that few computers have (attack surface reduction). Weavr is new and not signed yet. Whoever looks after this computer can make an exception for {0}; then run this again." "Microsoft Defender onu, az bilgisayarda bulunan programlara kar\u015f\u0131 bir kuralla durdurdu (sald\u0131r\u0131 y\u00fczeyi azaltma). Weavr yeni ve hen\u00fcz imzal\u0131 de\u011fil. Bu bilgisayar\u0131n y\u00f6neticisi {0} i\u00e7in istisna tan\u0131mlayabilir; sonra bunu yeniden \u00e7al\u0131\u015ft\u0131r." $dir
    } elseif ($ids) {
        Text "A rule of this computer lets only known or signed programs start (Smart App Control, or one of your company). Weavr is not signed yet. Whoever looks after this computer can allow {0}; then run this again." "Bu bilgisayar\u0131n bir kural\u0131 yaln\u0131zca bilinen ya da imzal\u0131 programlar\u0131 ba\u015flat\u0131yor (Ak\u0131ll\u0131 Uygulama Denetimi ya da \u015firketinin kural\u0131). Weavr hen\u00fcz imzal\u0131 de\u011fil. Bu bilgisayar\u0131n y\u00f6neticisi {0} klas\u00f6r\u00fcne izin verebilir; sonra bunu yeniden \u00e7al\u0131\u015ft\u0131r." $dir
    } else {
        Text "Most likely an antivirus program or a rule of your company stopped it: Weavr is new and not signed yet. The history of that program names the file. Make an exception for {0} there, without turning the protection off, and run this again." "B\u00fcy\u00fck olas\u0131l\u0131kla bir vir\u00fcs program\u0131 ya da \u015firketinin bir kural\u0131 durdurdu: Weavr yeni ve hen\u00fcz imzal\u0131 de\u011fil. O program\u0131n ge\u00e7mi\u015finde dosyan\u0131n ad\u0131 yazar. Korumay\u0131 kapatmadan orada {0} i\u00e7in istisna tan\u0131mla ve bunu yeniden \u00e7al\u0131\u015ft\u0131r." $dir
    }
    throw "weavr: $head`n$(Text $keptEn $keptTr)`n$what"
}

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("weavr-app-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force $tmp | Out-Null
try {
    # ---- everything is here and checked before anything changes ----

    Get-Url "$releases/app/latest.json" "$tmp\app.json"
    $m = [IO.File]::ReadAllText("$tmp\app.json") | ConvertFrom-Json
    $t = $m.targets.$target
    if (-not $t -or -not $t.url -or -not $t.sha256) {
        Fail "there is no app for {0} yet" "{0} i\u00e7in hen\u00fcz uygulama yok" $target
    }
    if (-not ($t.url -match "^https://" -or $t.url.StartsWith("$releases/", [StringComparison]::Ordinal))) {
        Fail "the list of the app points outside HTTPS: {0}" "uygulaman\u0131n listesi HTTPS d\u0131\u015f\u0131n\u0131 g\u00f6steriyor: {0}" $t.url
    }
    # Whoever changed what weavr.dev offers would have to change the release at GitHub as well.
    # The address is made here and not read from the list. Weavr's own updates ask the same.
    $its = if ($t.version) { $t.version } else { $m.version }
    if ($its -notmatch "^[0-9A-Za-z.+-]+$") { Fail "unknown version: {0}" "bilinmeyen s\u00fcr\u00fcm: {0}" $its }
    $github = if ($releases -match "^http://") { "$releases/github" } else { "https://github.com" }
    $its_file = "weavr-app-$its-$target.zip"
    $code = Get-Answer "$github/weavr-dev/weavr-app/releases/download/app-$its/$its_file.sha256" "$tmp\sum"
    $sum = if ($code -eq 200) { [IO.File]::ReadAllText("$tmp\sum") } else { "" }
    $line = $sum -split "`n" | Where-Object { ($_.Trim() -split "\s+")[1] -ceq $its_file } | Select-Object -First 1
    $named = if ($line) { ($line.Trim() -split "\s+")[0] } else { "" }
    # A network that blocks GitHub gives no answer, or a page of its own. Nobody at weavr.dev can
    # bring that about, so it is said, and the installation goes on.
    if ($code -eq 404 -or ($code -eq 200 -and -not $named -and -not $sum.Contains("<"))) {
        Fail "GitHub has no app {0} for {1}, so it cannot be told whether this one is ours; nothing was installed. Please tell us: https://github.com/weavr-dev/weavr-app/issues" "GitHub'da {1} i\u00e7in uygulama {0} yok, bu y\u00fczden dosyan\u0131n bizim olup olmad\u0131\u011f\u0131 anla\u015f\u0131lam\u0131yor; hi\u00e7bir \u015fey kurulmad\u0131. L\u00fctfen bize bildir: https://github.com/weavr-dev/weavr-app/issues" @($its, $target)
    } elseif ($named -and $named -ne $t.sha256) {
        Fail "GitHub names another file for the app {0} than weavr.dev does; nothing was installed. Please tell us: https://github.com/weavr-dev/weavr-app/issues" "GitHub, uygulama {0} i\u00e7in weavr.dev'dekinden ba\u015fka bir dosya g\u00f6steriyor; hi\u00e7bir \u015fey kurulmad\u0131. L\u00fctfen bize bildir: https://github.com/weavr-dev/weavr-app/issues" $its
    } elseif (-not $named) {
        Say "GitHub does not answer here, so the app could not be compared with GitHub; it is compared with the list of weavr.dev alone" "GitHub buradan yan\u0131t vermiyor, bu y\u00fczden uygulama GitHub'dakiyle kar\u015f\u0131la\u015ft\u0131r\u0131lamad\u0131; yaln\u0131zca weavr.dev'in listesiyle kar\u015f\u0131la\u015ft\u0131r\u0131l\u0131yor"
    }
    Get-Url "$site/install.ps1" "$tmp\install.ps1"
    Get-Url "$site/app-uninstall.ps1" "$tmp\uninstall.ps1"
    Say "downloading the app {0}..." "uygulama {0} indiriliyor..." $m.version
    # The file may be at GitHub, which some networks block. A copy is beside the list, and is
    # compared like the file itself.
    $copy = "$releases/app/files/" + $t.url.Substring($t.url.LastIndexOf("/") + 1)
    try { Get-Url $t.url "$tmp\app.zip" }
    catch {
        if ($t.url -eq $copy) { throw }
        Say "cannot download {0}; taking the copy at {1}" "{0} indirilemedi; {1} adresindeki kopyas\u0131 al\u0131n\u0131yor" @($t.url, $copy)
        Get-Url $copy "$tmp\app.zip"
    }
    # .NET, not Get-FileHash or Expand-Archive: those fail when PowerShell 7 starts 5.1.
    $stream = [IO.File]::OpenRead("$tmp\app.zip")
    try { $got = -join ([Security.Cryptography.SHA256]::Create().ComputeHash($stream) | ForEach-Object { $_.ToString("x2") }) } finally { $stream.Close() }
    if ($got -ne $t.sha256.ToLowerInvariant()) {
        Fail "the download is damaged or was changed (checksum mismatch); nothing was installed" "indirilen dosya bozuk ya da de\u011fi\u015ftirilmi\u015f (sa\u011flama toplam\u0131 tutmuyor); hi\u00e7bir \u015fey kurulmad\u0131"
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::ExtractToDirectory("$tmp\app.zip", "$tmp\unpacked")
    if (-not (Test-Path "$tmp\unpacked\weavr-app.exe")) {
        Fail "the download holds no weavr-app.exe" "indirilen dosyada weavr-app.exe yok"
    }
    # What install.ps1 changes, it says itself.
    Say "the app goes into the Start menu and into the list of installed apps, where it can be removed." "uygulama Ba\u015flat men\u00fcs\u00fcne ve y\u00fckl\u00fc uygulamalar listesine eklenir; oradan kald\u0131r\u0131labilir."

    # ---- the service and the command ----

    # Theirs is the only place that knows how; if it fails, it says why and this ends.
    # Its last line says to run the command in a terminal; this script ends with its own.
    & ([scriptblock]::Create([IO.File]::ReadAllText("$tmp\install.ps1"))) 6>&1 |
        Where-Object { "$_" -notmatch ": weavr$" } | ForEach-Object { Write-Host $_ }

    # ---- the app beside them ----

    # An app that runs cannot be replaced but can be renamed. It notices, and offers to reopen.
    $stamp = [DateTime]::UtcNow.ToString("yyyyMMddHHmmssfff")
    $place = Join-Path $dir "weavr-app.exe"
    Copy-Item -LiteralPath "$tmp\unpacked\weavr-app.exe" -Destination "$dir\weavr-app.new-$stamp.exe"
    $null = Test-Program "$dir\weavr-app.new-$stamp.exe" "The service and the command are installed; the app was left as it was." "Servis ve komut kuruldu; uygulama oldu\u011fu gibi kald\u0131."
    if (Test-Path -LiteralPath $place) { Rename-Item -LiteralPath $place -NewName "weavr-app.old-$stamp.exe" }
    Rename-Item -LiteralPath "$dir\weavr-app.new-$stamp.exe" -NewName "weavr-app.exe"
    Copy-Item -LiteralPath "$tmp\uninstall.ps1" -Destination "$dir\uninstall.ps1" -Force
    Get-ChildItem -LiteralPath $dir -Filter "weavr-app.old-*.exe" |
        ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue }
} finally {
    # Also after Ctrl+C, and for an earlier run that ended between two renames: an app that is
    # missing gets its latest copy back.
    if ((Test-Path -LiteralPath $dir) -and -not (Test-Path -LiteralPath (Join-Path $dir "weavr-app.exe"))) {
        Get-ChildItem -LiteralPath $dir -Filter "weavr-app.old-*.exe" -ErrorAction SilentlyContinue |
            Sort-Object Name | Select-Object -Last 1 |
            ForEach-Object { Rename-Item -LiteralPath $_.FullName -NewName "weavr-app.exe" -ErrorAction SilentlyContinue }
    }
    Get-ChildItem -LiteralPath $dir -Filter "weavr-app.new-*.exe" -ErrorAction SilentlyContinue |
        ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue }
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}

# ---- where a person finds it ----

New-Item -ItemType Directory -Force $menu | Out-Null
$link = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $menu "Weavr.lnk"))
$link.TargetPath = $place
$link.WorkingDirectory = $dir
$link.Save()

$key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($appKey)
$key.SetValue("DisplayName", "Weavr")
$key.SetValue("DisplayVersion", [string]$m.version)
$key.SetValue("Publisher", "Weavr")
$key.SetValue("DisplayIcon", $place)
$key.SetValue("InstallLocation", $dir)
$key.SetValue("UninstallString", "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$dir\uninstall.ps1`"")
$key.SetValue("NoModify", 1, "DWord")
$key.SetValue("NoRepair", 1, "DWord")
$key.Close()

if (Get-ChildItem -LiteralPath $dir -Filter "weavr-app.old-*.exe") {
    Say "the app that is open goes on with the version before; it offers to reopen." "a\u00e7\u0131k olan uygulama \u00f6nceki s\u00fcr\u00fcmle s\u00fcr\u00fcyor; yeniden a\u00e7may\u0131 kendisi \u00f6nerir."
}
Say "done. Open Weavr from the Start menu, or run weavr in a new terminal." "tamam. Weavr'\u0131 Ba\u015flat men\u00fcs\u00fcnden a\u00e7 ya da yeni bir terminalde weavr yaz."
}
