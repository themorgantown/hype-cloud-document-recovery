#!/bin/bash
# Build dist/Hype File Recovery <version>.zip for a GitHub release.
# Writes only inside dist/. Refuses to overwrite an existing zip; never deletes
# anything except the staging folder it creates in dist/ during this run.
set -euo pipefail
umask 022
[[ $(/usr/bin/uname -s) == Darwin ]] || { printf 'Run this on a Mac.\n' >&2; exit 1; }
version=1.1
root=$(cd "$(/usr/bin/dirname "$0")" && pwd)
dist="$root/dist"
name="Hype File Recovery $version"
zip="$dist/$name.zip"

# Every shipped file must carry the same version.
for f in README.txt CHANGES.txt Source/recover-hype.sh "Source/Hype File Recovery.applescript" "Install Hype File Recovery.command"; do
    [[ -f "$root/$f" ]] || { printf 'Missing %s\n' "$f" >&2; exit 1; }
    /usr/bin/grep -qiF "recovery $version" "$root/$f" || { printf 'Version %s not found in %s\n' "$version" "$f" >&2; exit 1; }
done
/usr/bin/grep -qx "version=$version" "$root/Install Hype File Recovery.command" || { printf 'Installer version differs from %s\n' "$version" >&2; exit 1; }

/bin/mkdir -p "$dist"
if [[ -e "$zip" || -L "$zip" ]]; then
    printf 'Already exists, not overwritten: %s\nBump the version or move the old zip away yourself.\n' "$zip" >&2
    exit 1
fi

stage=''
# Remove only the staging folder created below (directly in dist/).
cleanup() {
    [[ -n "$stage" && "${stage%/*}" == "$dist" && "${stage##*/}" == .release-staging.* && -d "$stage" && ! -L "$stage" ]] || return 0
    /bin/chmod -R u+rwX "$stage" 2> /dev/null || true
    /bin/rm -rf -- "$stage" || true
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
stage=$(/usr/bin/mktemp -d "$dist/.release-staging.XXXXXXXX")

pkg="$stage/$name"
/bin/mkdir "$pkg"
# cp -X drops extended attributes; the Source/* glob skips .DS_Store and other dotfiles.
/bin/cp -X "$root/README.txt" "$root/CHANGES.txt" "$root/Install Hype File Recovery.command" "$pkg/"
/bin/mkdir "$pkg/Source"
/bin/cp -RX "$root"/Source/* "$pkg/Source/"
/bin/chmod 755 "$pkg/Install Hype File Recovery.command" "$pkg/Source/recover-hype.sh"
/usr/bin/ditto -c -k --keepParent --norsrc --noextattr --noqtn "$pkg" "$stage/out.zip"
/bin/mv -n "$stage/out.zip" "$zip"
[[ -f "$zip" && ! -e "$stage/out.zip" ]] || { printf 'Could not create %s\n' "$zip" >&2; exit 1; }
printf '%s\n' "$zip"
