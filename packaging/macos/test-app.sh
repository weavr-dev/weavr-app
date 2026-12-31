#!/bin/sh
# Tests app.sh the way people run it ("curl … | sh") against a local web server, and uninstall.sh.
# The programs are small stand-ins. Everything happens in a temporary folder: neither the person's
# Weavr nor their Applications are touched. On a Mac only.
#
#   sh packaging/macos/test-app.sh <weavr's install.sh> [<the app's archive>]
#
# With the archive of a build, that one is also installed and opened, as a person would, in a home
# of its own. That needs a screen, and python3 for the web server.
set -eu

here="$(cd "$(dirname "$0")" && pwd)"
installer="$1"
archive="${2:-}"
root="$(cd "$(mktemp -d -t weavr-app-test)" && pwd -P)"
serve="$root/serve"
releases="$serve/releases"
dir="$root/Elif's bin"
applications="$root/My Applications"
bundle="$applications/Weavr.app"
failures=0
check() { # name, then a command that has to succeed
    name="$1"; shift
    if "$@"; then echo "PASS $name"; else echo "FAIL $name"; sed 's/^/     /' "$root/said"; failures=$((failures + 1)); fi
}
holds() { grep -q -- "$1" "$2"; }
not() { ! "$@"; }
mkdir -p "$releases/files" "$releases/app/files"
cp "$here/app.sh" "$serve/app.sh"
cp "$here/uninstall.sh" "$serve/app-uninstall.sh"
cp "$installer" "$serve/install.sh"
case "$(uname -m)" in arm64) target=macos-aarch64 ;; *) target=macos-x86_64 ;; esac
port=$((20000 + $$ % 20000))
base="http://127.0.0.1:$port"

program() { printf '#!/bin/sh\necho "%s"\n' "$2" > "$1"; chmod 755 "$1"; }
# A release as weavr.dev has it: an archive and the list that names it.
list() { # list's file, address of the archive, its SHA-256, version
    cat > "$1" <<EOF
{
  "version": "$4",
  "commit": "abc1234",
  "date": "2026-01-01T00:00:00Z",
  "targets": {
    "windows-x86_64": {
      "version": "9.9.9",
      "url": "$base/not-this-one.zip",
      "sha256": "0000000000000000000000000000000000000000000000000000000000000000"
    },
    "$target": {
      "version": "$4",
      "url": "$2",
      "sha256": "$3"
    }
  }
}
EOF
}
sha() { shasum -a 256 "$1" | cut -d' ' -f1; }
core() { # version
    stage="$root/core-$1"; mkdir -p "$stage"
    program "$stage/weavr" "weavr $1"; program "$stage/weavr-core" "weavr-core $1+abc1234"
    tar -czf "$releases/files/weavr-$1-$target.tar.gz" -C "$stage" weavr weavr-core
    list "$releases/latest.json" "$base/releases/files/weavr-$1-$target.tar.gz" "$(sha "$releases/files/weavr-$1-$target.tar.gz")" "$1"
    there="$releases/github/weavr-dev/weavr/releases/download/v$1"; mkdir -p "$there"
    echo "$(sha "$releases/files/weavr-$1-$target.tar.gz")  weavr-$1-$target.tar.gz" > "$there/SHA256SUMS"
}
app() { # version, SHA-256 or nothing, address or nothing, what the program does or nothing
    stage="$root/app-$1"; mkdir -p "$stage"
    program "$stage/weavr-app" "weavr-app $1+abc1234"
    [ -z "${4:-}" ] || printf '#!/bin/sh\n%s\n' "$4" > "$stage/weavr-app"
    mkdir -p "$stage/Weavr.app/Contents/Resources"
    cp "$here/Info.plist" "$stage/Weavr.app/Contents/"
    cp "$here/../../assets/weavr.icns" "$stage/Weavr.app/Contents/Resources/Weavr.icns"
    file="weavr-app-$1-$target.tar.gz"
    tar -czf "$releases/app/files/$file" -C "$stage" weavr-app Weavr.app
    list "$releases/app/latest.json" "${3:-$base/releases/app/files/$file}" "${2:-$(sha "$releases/app/files/$file")}" "$1"
    at_github "$1" "${2:-$(sha "$releases/app/files/$file")}  $file"
}
at_github() { # version, what GitHub has for it
    there="$releases/github/weavr-dev/weavr-app/releases/download/app-$1"; mkdir -p "$there"
    echo "$2" > "$there/weavr-app-$1-$target.tar.gz.sha256"
}
run() { # script
    status=0
    curl -fsSL "$base/$1" | env LC_ALL="${speak:-en_US.UTF-8}" WEAVR_RELEASES_URL="${from:-$base/releases}" \
        WEAVR_INSTALL_DIR="$dir" WEAVR_APPLICATIONS="$applications" WEAVR_LAUNCH_AGENTS="$root/LaunchAgents" sh > "$root/said" 2>&1 || status=$?
}

python3 -m http.server "$port" --bind 127.0.0.1 --directory "$serve" > /dev/null 2>&1 &
server=$!
opened=
trap 'kill $server $opened 2>/dev/null || true; rm -rf "$root"' EXIT
tries=0
until curl -fs "$base/app.sh" > /dev/null; do tries=$((tries + 1)); [ $tries -lt 100 ] || { echo "the web server does not answer"; exit 1; }; sleep 0.2; done

# ---- what must not be installed, on a Mac without Weavr ----

core 1.0.0
nothing() { [ "$status" != 0 ] && [ ! -e "$dir" ] && [ ! -e "$applications" ]; }
run app.sh; check "without a release of the app nothing is installed" nothing
app 1.0.0 0000000000000000000000000000000000000000000000000000000000000000
run app.sh; check "a changed download is refused, and nothing is installed" nothing
check "and it says so" holds "checksum mismatch" "$root/said"
# Whole by the site's own list, but GitHub knows another file, or none.
three=3333333333333333333333333333333333333333333333333333333333333333
app 1.0.0
at_github 1.0.0 "$three  weavr-app-1.0.0-$target.tar.gz"
run app.sh; check "another file at GitHub is refused" nothing
check "and it says so" holds "GitHub names another file" "$root/said"
at_github 1.0.0 "$three  another.tar.gz"
run app.sh; check "a file that GitHub does not name is refused" nothing
rm -r "$releases/github/weavr-dev/weavr-app"
run app.sh; check "a version that GitHub does not have is refused" nothing
app 1.0.0 "" "http://example.org/app.tar.gz"
run app.sh; check "a list that points outside HTTPS is refused" nothing
app 1.0.0 "" "" "exit 137"
run app.sh; check "an app that macOS does not start is not installed" nothing
from="http://example.org/releases" run app.sh; check "releases are not taken from an unprotected address" nothing
from=

# ---- the first time ----

app 1.0.0
run app.sh
installed() { [ "$status" = 0 ] && [ "$("$dir/weavr-app" --version)" = "weavr-app $1+abc1234" ] && [ "$("$dir/weavr" --version)" = "weavr $2" ] && [ -x "$dir/weavr-core" ]; }
check "all three programs are there" installed 1.0.0 1.0.0
check "Weavr.app describes itself in words macOS reads" plutil -lint -s "$bundle/Contents/Info.plist"
check "it has the icon" cmp -s "$bundle/Contents/Resources/Weavr.icns" "$here/../../assets/weavr.icns"
leads() { [ "$("$bundle/Contents/MacOS/Weavr" --version)" = "weavr-app $1+abc1234" ]; }
check "Weavr.app leads to the program" leads 1.0.0
check "its signature holds" codesign --verify --strict "$bundle"
check "the last word is how to open it, not the one of the command" not holds ': weavr$' "$root/said"

# ---- once more, with a newer app ----

app 1.0.1
run app.sh
check "a second time renews the app" installed 1.0.1 1.0.0
check "Weavr.app leads to the newer one" leads 1.0.1
# As Weavr's own update does: it replaces the program and knows nothing of Weavr.app.
program "$dir/weavr-app.next" "weavr-app 1.0.2+abc1234"; mv -f "$dir/weavr-app.next" "$dir/weavr-app"
check "and to what an update puts there" leads 1.0.2
check "whose signature still holds" codesign --verify --strict "$bundle"
clean() { [ -z "$(find "$dir" "$applications" -name '*.new' -o -name '.weavr*')" ]; }
check "nothing half done is left" clean
app 1.0.3 "" "$base/releases/gone.tar.gz"; cp "$releases/app/files/weavr-app-1.0.3-$target.tar.gz" "$releases/app/files/gone.tar.gz"
run app.sh
check "where the file cannot be had, the copy beside the list is taken" installed 1.0.3 1.0.0
at_github 1.0.3 "<html>blocked</html>"
run app.sh
check "where GitHub cannot be asked, it goes on" installed 1.0.3 1.0.0
check "and it says so" holds "could not be compared with GitHub" "$root/said"
speak=tr_TR.UTF-8 run app.sh
check "it speaks Turkish" holds "tamam. Weavr'ı" "$root/said"
speak=

# ---- removing it ----

echo mine > "$dir/other"; echo old > "$dir/weavr-app.old-20260101000000000"
# The app writes this one when its owner wants it to start at login.
agents="$root/LaunchAgents"; mkdir "$agents"
starts() { printf '<array>\n        <string>%s</string>\n        <string>--service</string>\n</array>\n' "$1" > "$agents/$2.plist"; }
starts "$dir/weavr-app" dev.weavr.app; starts "$dir/weavr-app" org.example.other
run app-uninstall.sh
check "nothing of it starts at login any more, and what others have there does" [ "$(ls "$agents")" = org.example.other.plist ]
starts /opt/weavr/weavr-app dev.weavr.app
env WEAVR_INSTALL_DIR="$dir" WEAVR_APPLICATIONS="$applications" WEAVR_LAUNCH_AGENTS="$agents" sh "$here/uninstall.sh" > /dev/null
check "the entry of a copy in another folder stays" [ -f "$agents/dev.weavr.app.plist" ]
gone() { [ "$status" = 0 ] && [ ! -e "$bundle" ] && [ "$(ls "$dir")" = other ]; }
check "removing takes ours and leaves the rest" gone

# ---- a real build, opened as a person opens it ----

if [ -n "$archive" ]; then
    rm -rf "$dir" "$applications"
    cp "$archive" "$releases/app/files/"
    number="$(basename "$archive" | sed 's/^weavr-app-//; s/-macos-.*//')"
    list "$releases/app/latest.json" "$base/releases/app/files/$(basename "$archive")" "$(sha "$archive")" "$number"
    at_github "$number" "$(sha "$archive")  $(basename "$archive")"
    # The service and the command that people have, from GitHub: they run on the machine that builds
    # the release, so nothing that weavr.dev names is started here.
    mkdir -p "$root/real"
    github="https://github.com/weavr-dev/weavr/releases/download"
    # install.sh reads an address; the list at GitHub names the file, whose number is its release.
    curl -fsSL --retry 5 "$github/edge/manifest.json" |
        sed "s|\"file\": *\"\(weavr-\([0-9.]*\)-[^\"/]*\)\"|\"url\": \"$github/v\2/\1\"|" > "$releases/latest.json"
    # What GitHub names for them, which install.sh compares.
    for one in $(sed -n 's|.*/v\([0-9.]*\)/weavr-.*|\1|p' "$releases/latest.json" | sort -u); do
        mkdir -p "$releases/github/weavr-dev/weavr/releases/download/v$one"
        curl -fsSL --retry 5 "$github/v$one/SHA256SUMS" -o "$releases/github/weavr-dev/weavr/releases/download/v$one/SHA256SUMS"
    done
    run app.sh
    check "the build is installed with the service people have" [ "$status" = 0 ]
    home="$root/home"; mkdir "$home"
    # A folder that only the person's shell knows, as those of many agents.
    mkdir "$root/zsh" "$root/agents"; echo "export PATH=\"\$PATH:$root/agents\"" > "$root/zsh/.zprofile"
    # With the few folders on the PATH that the Finder gives it.
    env -i HOME="$HOME" USER="$USER" PATH=/usr/bin:/bin:/usr/sbin:/sbin \
        open -n --env WEAVR_HOME="$home" --env SHELL=/bin/zsh --env ZDOTDIR="$root/zsh" "$bundle"
    window() { [ -S "$home/app.door" ] && [ -f "$home/daemon.json" ]; }
    tries=0; until window || [ $tries -ge 60 ]; do tries=$((tries + 1)); sleep 1; done
    check "opened from Weavr.app it runs and has started the service" window
    opened="$(pgrep -f "^($bundle/Contents/MacOS/Weavr|$dir/weavr-app)" | tr '\n' ' ')"
    ours="$(echo "$opened" | cut -d' ' -f1)"
    lsappinfo info -only bundleid,name "$ours" > "$root/said" 2>&1 || true
    check "macOS takes it for Weavr, so its messages and its icon are Weavr's" holds 'dev.weavr.app' "$root/said"
    service="$(pgrep -f "^$dir/weavr-core" | tr '\n' ' ')"
    ps eww -o command= -p "${service%% *}" > "$root/said" 2>&1 || true
    check "the service looks for agents where the person's shell does" holds "$root/agents" "$root/said"
    # What is in the window, seen from outside. Off by default: it takes a picture of the whole screen.
    if [ -n "${WEAVR_PICTURE:-}" ]; then
        words() { screencapture -x "$WEAVR_PICTURE" && swift "$here/words.swift" "$WEAVR_PICTURE" > "$root/said" 2>&1 && holds "Settings" "$root/said"; }
        tries=0; until words || [ $tries -ge 5 ]; do tries=$((tries + 1)); sleep 3; done
        check "its window shows words" holds "Settings" "$root/said"
    fi
    open "$bundle" --env WEAVR_HOME="$home"; sleep 4
    alone() { [ "$(pgrep -f "^($bundle/Contents/MacOS/Weavr|$dir/weavr-app)" | wc -l | tr -d ' ')" = 1 ]; }
    check "opened again there is still one" alone
    # shellcheck disable=SC2086
    kill $opened; sleep 3
    check "the terminals' service goes on when the app is closed" pgrep -qf "^$dir/weavr-core"
    # shellcheck disable=SC2086
    kill $service 2>/dev/null || true
    opened=
fi

[ "$failures" = 0 ] || { echo "$failures failed"; exit 1; }
echo "all passed"
