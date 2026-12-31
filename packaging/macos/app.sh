#!/bin/sh
# Installs Weavr with its desktop app on a Mac (Apple silicon and Intel):
#
#   curl -fsSL https://weavr.dev/app.sh | sh
#
# The local service and the weavr command are installed by weavr.dev's install.sh, which this runs;
# the app's program is put beside them, into ~/.local/bin, where Weavr renews all three. What you
# open is Weavr.app in the folder Applications of your home: it only leads to that program. No
# administrator rights. The app is downloaded and checked against the SHA-256 in its release list
# before anything changes. Running it again updates all of it; what runs keeps running.
#
# Those of install.sh hold here too; WEAVR_VERSION is about the service and the command, the app is
# always the latest.
#   WEAVR_INSTALL_DIR     where the programs go
#   WEAVR_NO_AUTO_UPDATE  1 turns off the daily look for new versions, also of the app
#   WEAVR_RELEASES_URL    where releases come from (tests); the scripts are looked for beside it
#   WEAVR_APPLICATIONS    where Weavr.app goes (default: ~/Applications)

set -eu

# LANG says nothing on many Macs; the system knows the language.
language="${LC_ALL:-${LC_MESSAGES:-$(defaults read -g AppleLocale 2>/dev/null || echo "${LANG:-}")}}"
case "$language" in
    tr*) turkish=1 ;;
    *) turkish=0 ;;
esac
say() { if [ "$turkish" = 1 ]; then echo "weavr: $2"; else echo "weavr: $1"; fi; }
fail() { say "$1" "$2" >&2; exit 1; }

[ "$(uname -s)" = Darwin ] || fail "this installs the app for a Mac; for Windows and Linux see https://weavr.dev" \
    "bu, Mac uygulamasını kurar; Windows ve Linux için: https://weavr.dev"
case "$(uname -m)" in
    arm64) target="macos-aarch64" ;;
    *) target="macos-x86_64" ;;
esac
# A shell running under Rosetta says x86_64 on an Apple silicon Mac.
[ "$(sysctl -n sysctl.proc_translated 2>/dev/null || true)" != 1 ] || target="macos-aarch64"

releases="${WEAVR_RELEASES_URL:-https://weavr.dev/releases}"
releases="${releases%/}"
case "$releases" in
    https://*) ;;
    http://127.0.0.1:* | http://127.0.0.1/* | http://localhost:* | http://localhost/*) ;;
    *) fail "downloads must use HTTPS: $releases" "indirme HTTPS ile yapılmalı: $releases" ;;
esac
site="${releases%/releases}"
dir="${WEAVR_INSTALL_DIR:-$HOME/.local/bin}"
dir="${dir%/}"
case "$dir" in
    /*) ;;
    *) dir="$PWD/$dir" ;;
esac
applications="${WEAVR_APPLICATIONS:-$HOME/Applications}"
bundle="${applications%/}/Weavr.app"

tmp="$(mktemp -d -t weavr-app)"
trap 'rm -rf "$tmp" "$bundle.new"; rm -f "$dir/.weavr-app.new" 2>/dev/null || true' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

fetch() { curl -fsSL --connect-timeout 20 "$1" -o "$2"; }
need() { fetch "$1" "$2" || fail "cannot download $1" "$1 indirilemedi"; }

# ---- everything is here and checked before anything changes ----

need "$releases/app/latest.json" "$tmp/app.json"
# The list has one key per line; no JSON tool is needed.
field() {
    sed -n "/\"$target\"/,/}/p" "$tmp/app.json" | sed -n "s/.*\"$1\": *\"\\([^\"]*\\)\".*/\\1/p" | head -n 1
}
url="$(field url)"
expected="$(field sha256)"
version="$(field version)"
if [ -z "$url" ] || [ -z "$expected" ] || [ -z "$version" ]; then
    fail "there is no app for $target yet" "$target için henüz uygulama yok"
fi
case "$url" in
    https://*) ;;
    "$releases"/*) ;;
    *) fail "the list of the app points outside HTTPS: $url" "uygulamanın listesi HTTPS dışını gösteriyor: $url" ;;
esac
# It becomes a part of an address below.
case "$version" in *[!0-9A-Za-z.+-]*) fail "unknown version: $version" "bilinmeyen sürüm: $version" ;; esac
# Whoever changed what weavr.dev offers would have to change the release at GitHub as well. The
# address is made here and not read from the list. Weavr's own updates ask the same.
github="https://github.com"
case "$releases" in http://*) github="$releases/github" ;; esac
file="weavr-app-$version-$target.tar.gz"
code="$(curl -sL --connect-timeout 20 --max-time 40 -w '%{http_code}' -o "$tmp/sum" \
    "$github/weavr-dev/weavr-app/releases/download/app-$version/$file.sha256" || true)"
named="$(awk -v file="$file" '$2 == file { print $1; exit }' "$tmp/sum" 2>/dev/null || true)"
# A network that blocks GitHub gives no answer, or a page of its own. Nobody at weavr.dev can bring
# that about, so it is said, and the installation goes on.
if [ "$code" = 404 ] || { [ "$code" = 200 ] && [ -z "$named" ] && ! head -c 200 "$tmp/sum" | grep -q '<'; }; then
    fail "GitHub has no app $version for $target, so it cannot be told whether this one is ours; nothing was installed. Please tell us: https://github.com/weavr-dev/weavr-app/issues" \
        "GitHub'da $target için uygulama $version yok, bu yüzden dosyanın bizim olup olmadığı anlaşılamıyor; hiçbir şey kurulmadı. Lütfen bize bildir: https://github.com/weavr-dev/weavr-app/issues"
elif [ -n "$named" ] && [ "$named" != "$expected" ]; then
    fail "GitHub names another file for the app $version than weavr.dev does; nothing was installed. Please tell us: https://github.com/weavr-dev/weavr-app/issues" \
        "GitHub, uygulama $version için weavr.dev'dekinden başka bir dosya gösteriyor; hiçbir şey kurulmadı. Lütfen bize bildir: https://github.com/weavr-dev/weavr-app/issues"
elif [ -z "$named" ]; then
    say "GitHub does not answer here, so the app could not be compared with GitHub; it is compared with the list of weavr.dev alone" \
        "GitHub buradan yanıt vermiyor, bu yüzden uygulama GitHub'dakiyle karşılaştırılamadı; yalnızca weavr.dev'in listesiyle karşılaştırılıyor"
fi
need "$site/install.sh" "$tmp/install.sh"
say "downloading the app $version..." "uygulama $version indiriliyor..."
# The file may be at GitHub, which some networks block. A copy is beside the list, and is compared
# like the file itself.
copy="$releases/app/files/${url##*/}"
if ! fetch "$url" "$tmp/app.tar.gz"; then
    [ "$url" != "$copy" ] || fail "cannot download $url" "$url indirilemedi"
    say "cannot download $url; taking the copy at $copy" "$url indirilemedi; $copy adresindeki kopyası alınıyor"
    need "$copy" "$tmp/app.tar.gz"
fi
if [ "$(shasum -a 256 "$tmp/app.tar.gz" | cut -d' ' -f1)" != "$expected" ]; then
    fail "the download is damaged or was changed (checksum mismatch); nothing was installed" \
        "indirilen dosya bozuk ya da değiştirilmiş (sağlama toplamı tutmuyor); hiçbir şey kurulmadı"
fi
mkdir "$tmp/unpacked"
tar -xzf "$tmp/app.tar.gz" -C "$tmp/unpacked"
for part in weavr-app Weavr.app/Contents/Info.plist Weavr.app/Contents/Resources/Weavr.icns; do
    [ -f "$tmp/unpacked/$part" ] || fail "the download holds no $part" "indirilen dosyada $part yok"
done
# Once, before it takes the place of one that works: an older macOS may refuse it.
if ! build="$("$tmp/unpacked/weavr-app" --version 2>"$tmp/why")"; then
    cat "$tmp/why" >&2
    fail "macOS did not let the app start; nothing was installed" "macOS uygulamayı başlatmadı; hiçbir şey kurulmadı"
fi

# ---- the service and the command ----

# Theirs is the only place that knows how; if it fails, it says why and this ends. Its last line
# says to run the command; this script ends with its own.
if ! sh "$tmp/install.sh" > "$tmp/said" 2>&1; then
    cat "$tmp/said" >&2
    exit 1
fi
grep -v ': weavr$' "$tmp/said" || true

# ---- the app beside them, and what a person opens ----

cp "$tmp/unpacked/weavr-app" "$dir/.weavr-app.new"
chmod 755 "$dir/.weavr-app.new"
# A rename replaces the file even while the app runs. It notices, and offers to reopen.
mv -f "$dir/.weavr-app.new" "$dir/weavr-app"

mkdir -p "$applications"
rm -rf "$bundle.new"
cp -R "$tmp/unpacked/Weavr.app" "$bundle.new"
mkdir -p "$bundle.new/Contents/MacOS"
# It leads to the program instead of holding it: Weavr renews the program, and never this. A link
# would do, but macOS accepts no signature on an app that begins with one.
quoted="$(printf %s "$dir/weavr-app" | sed "s/'/'\\\\''/g")"
cat > "$bundle.new/Contents/MacOS/Weavr" <<LAUNCHER
#!/bin/sh
program='$quoted'
if [ ! -x "\$program" ]; then
    osascript -e 'display alert "Weavr" message "The program is missing. Install Weavr again: https://weavr.dev"' >/dev/null
    exit 1
fi
exec "\$program" "\$@"
LAUNCHER
chmod 755 "$bundle.new/Contents/MacOS/Weavr"
codesign --force --sign - "$bundle.new" 2>/dev/null || true
rm -rf "$bundle"
mv "$bundle.new" "$bundle"
# So that Spotlight and the Dock know the new one at once.
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$bundle" 2>/dev/null || true

say "installed $build and $bundle" "$build ve $bundle kuruldu"
say "to remove it: curl -fsSL $site/app-uninstall.sh | sh" "kaldırmak için: curl -fsSL $site/app-uninstall.sh | sh"
say "done. Open Weavr with Spotlight (Cmd+Space), or run: open '$bundle'" \
    "tamam. Weavr'ı Spotlight ile aç (Cmd+Boşluk) ya da çalıştır: open '$bundle'"
