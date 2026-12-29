#!/bin/sh
# Removes Weavr's programs and Weavr.app from a Mac:
#
#   curl -fsSL https://weavr.dev/app-uninstall.sh | sh
#
# It never ends what runs: terminals go on until you end them or log out. Workspaces, settings and
# names of terminals are kept, and it says where. The same options from the environment as app.sh.

set -eu

language="${LC_ALL:-${LC_MESSAGES:-$(defaults read -g AppleLocale 2>/dev/null || echo "${LANG:-}")}}"
say() { case "$language" in tr*) echo "weavr: $2" ;; *) echo "weavr: $1" ;; esac; }

dir="${WEAVR_INSTALL_DIR:-$HOME/.local/bin}"
dir="${dir%/}"
applications="${WEAVR_APPLICATIONS:-$HOME/Applications}"
bundle="${applications%/}/Weavr.app"

# Another program may have that name: only ours goes.
if grep -q '<string>dev.weavr.app</string>' "$bundle/Contents/Info.plist" 2>/dev/null; then rm -rf "$bundle"; fi
# With which it starts when the person logs in, if they turned that on. Nothing is told to stop.
agent="${WEAVR_LAUNCH_AGENTS:-$HOME/Library/LaunchAgents}/dev.weavr.app.plist"
if grep -qF "<string>$(printf %s "$dir/weavr-app" | sed 's/&/\&amp;/g; s/</\&lt;/g; s/>/\&gt;/g')</string>" "$agent" 2>/dev/null; then rm -f "$agent"; fi
# Only what the installer and the updates put there, by name: the folder holds other programs, too.
for program in weavr weavr-app weavr-core; do
    rm -f "$dir/$program" "$dir/$program".old-[0-9]*
done
say "removed. Your workspaces and settings are kept in ~/Library/Application Support/dev.weavr.weavr." \
    "kaldırıldı. Çalışma alanların ve ayarların ~/Library/Application Support/dev.weavr.weavr içinde duruyor."
say "what still runs goes on until you end it or log out." "hâlâ çalışanlar sen bitirene ya da oturumu kapatana kadar sürer."
