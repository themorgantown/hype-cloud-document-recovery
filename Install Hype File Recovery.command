#!/bin/bash
# Hype File Recovery 1.4 — build the droplet locally using the macOS AppleScript compiler.
set -euo pipefail
umask 022
if [[ $(/usr/bin/uname -s) != Darwin ]]; then
    printf 'This installer must run on a Mac.\n' >&2; exit 1
fi
root=$(cd "$(/usr/bin/dirname "$0")" && pwd)
app_dir="$HOME/Applications"
app="$app_dir/Hype File Recovery.app"
version=1.4
work=''
# Only remove the staging folder this run created: directly in ~/Applications
# and named .hype-install.*. The installed app is never removed or replaced.
cleanup() {
    [[ -n "$work" && "${work%/*}" == "$app_dir" && "${work##*/}" == .hype-install.* && -d "$work" && ! -L "$work" ]] || return 0
    /bin/chmod -R u+rwX "$work" 2> /dev/null || true
    /bin/rm -rf -- "$work" || true
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
/bin/mkdir -p "$app_dir"
if [[ -e "$app" || -L "$app" ]]; then
    printf 'An app already exists at:\n%s\nTo update, drag the old app to the Trash, then run the installer again.\nNo files were changed.\n' "$app" >&2
    exit 1
fi
work=$(/usr/bin/mktemp -d "$app_dir/.hype-install.XXXXXXXX")
built="$work/Hype File Recovery.app"
/usr/bin/osacompile -o "$built" "$root/Source/Hype File Recovery.applescript"
# cat, not cp: cp (even cp -X) copies the download quarantine flag onto the helper.
/bin/cat "$root/Source/recover-hype.sh" > "$built/Contents/Resources/recover-hype.sh"
/bin/chmod 755 "$built/Contents/Resources/recover-hype.sh"
# Identify the app (osacompile leaves these out), then sign: editing Info.plist or
# adding files invalidates the signature, so this must come before codesign.
plist="$built/Contents/Info.plist"
/usr/bin/plutil -replace CFBundleIdentifier -string local.hypefilerecovery "$plist"
/usr/bin/plutil -replace CFBundleShortVersionString -string "$version" "$plist"
/usr/bin/plutil -replace CFBundleVersion -string "$version" "$plist"
# No LSMinimumSystemVersion: the app is compiled on the Mac it runs on.
# The bundle was modified after compilation. Apply a local ad-hoc signature.
/usr/bin/codesign --force --sign - "$built"
/usr/bin/codesign --verify "$built"
# No existing installation is replaced. On macOS mv -n refuses replacement.
if [[ -e "$app" || -L "$app" ]]; then
    printf 'An app already exists at %s.\n' "$app" >&2; exit 1
fi
/bin/mv -n "$built" "$app_dir/"
[[ ! -e "$built" && -d "$app" ]] || { printf 'Could not install the app.\n' >&2; exit 1; }
printf '\nInstalled: %s\nDrag downloaded .hype.pkgf files onto the app, or open it to choose files.\n' "$app"
if [[ -t 1 ]]; then /usr/bin/open -R "$app" || true; fi
