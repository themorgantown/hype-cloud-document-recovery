#!/bin/bash
# Hype File Recovery 1.4 — recover a locally downloaded Hype package archive.
# Usage: recover-hype.sh /absolute/path/Project.hype.pkgf
# stdout: recovered path only; stderr: errors. Never modifies the input archive.
# Never deletes anything it did not create in this run (see remove_ours).
set -euo pipefail
umask 077
shopt -s nullglob dotglob nocasematch

fail() { printf '%s\n' "$*" >&2; exit 1; }
[[ $# -eq 1 ]] || fail 'Select exactly one archive per recovery invocation.'
source_path=$1
[[ "$source_path" = /* ]] || source_path="$PWD/$source_path"
# Collapse repeated slashes and strip trailing slashes (AppleScript passes
# folder paths with a trailing slash) so filename checks and remove_ours work.
while [[ "$source_path" == *//* ]]; do source_path=${source_path//\/\//\/}; done
while [[ "$source_path" != / && "$source_path" == */ ]]; do source_path=${source_path%/}; done
filename=${source_path##*/}
# A real Hype document is a package (a folder). Never touch it.
if [[ -d "$source_path" ]]; then
    case "$filename" in
        *.hype) fail 'This is already a Hype document (a package folder). There is nothing to recover.' ;;
    esac
fi
[[ -f "$source_path" && -r "$source_path" ]] || fail 'The archive is not a readable local file. Download it first.'
case "$filename" in
    *.hype.pkgf|*.hype.tgz|*.hype.tar|*.hype.zip) stem=${filename%.*} ;;
    *.hype.tar.gz) stem=${filename%.*}; stem=${stem%.*} ;;
    *.hype) stem=$filename ;; # a cloud download that is a regular file, not a package
    *) fail 'Select a .hype.pkgf, .hype.tar.gz, .hype.tgz, .hype.tar, .hype.zip or .hype file.' ;;
esac
base=${stem%.*}
[[ -n "$base" ]] || fail 'The archive has no document name.'
parent=${source_path%/*}
[[ -n "$parent" ]] || parent=/
[[ -w "$parent" ]] || fail 'The archive folder is not writable. Move the archive to Downloads and try again.'

work=''
reserved=''
# Remove only a directory created by this run: it must sit directly in $parent
# and its name must start with $2 and end with $3. Anything else is refused.
remove_ours() {
    local path=$1 prefix=$2 suffix=${3:-}
    [[ -n "$path" && "${path%/*}/" == "${parent%/}/" ]] || return 0
    [[ "${path##*/}" == "$prefix"*"$suffix" && -d "$path" && ! -L "$path" ]] || return 0
    /bin/chmod -R u+rwX "$path" 2> /dev/null || true
    /bin/rm -rf -- "$path" || true
}
cleanup() {
    remove_ours "$reserved" "$base" .hype
    remove_ours "$work" .hype-recovery.
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

# Keep staging on the same volume, separate from the original archive.
work=$(/usr/bin/mktemp -d "$parent/.hype-recovery.XXXXXXXX") || fail 'Could not create a temporary recovery folder.'
extract="$work/extracted"
/bin/mkdir "$extract"

# Cloud downloads may be plain tar, gzip tar or zip; tar detects the format.
# macOS tar (bsdtar) has path traversal protections enabled by default.
# Do not use -P/--absolute-paths, --insecure or --unlink-first.
if ! /usr/bin/tar --no-same-owner --no-same-permissions -xf "$source_path" -C "$extract" 2> "$work/error.log"; then
    # Only test the gzip stream after a failure so valid archives are not decompressed twice.
    if [[ $(/usr/bin/od -An -tx1 -N2 < "$source_path" | /usr/bin/tr -d ' \n') == 1f8b ]]; then
        /usr/bin/gzip -t < "$source_path" 2> /dev/null || fail 'This gzip archive is incomplete or damaged. Try downloading it again.'
    fi
    fail "Could not extract the archive (incomplete, damaged or not a supported archive): $(/usr/bin/head -c 700 "$work/error.log")"
fi
# Archive folders may lack owner permissions; chmod does not follow symlinks.
/bin/chmod -R u+rwX "$extract" || fail 'Could not inspect the extracted files.'

# Locate a package by its direct data.plist, not by its folder name. Stop
# descending once a package is found so embedded resources are not candidates.
# Symlinks are never followed.
candidate_count=0
candidate=''
plist=''
scan() {
    local dir=$1 entry
    for entry in "$dir"/*; do
        if [[ -f "$entry" && ! -L "$entry" && "${entry##*/}" == data.plist ]]; then
            candidate_count=$((candidate_count + 1))
            candidate=$dir
            plist=$entry
            return 0
        fi
    done
    for entry in "$dir"/*; do
        if [[ -d "$entry" && ! -L "$entry" && "${entry##*/}" != __MACOSX ]]; then
            scan "$entry"
        fi
    done
    return 0
}
scan "$extract"
[[ $candidate_count -gt 0 ]] || fail 'No Hype package containing data.plist was found in the archive.'
[[ $candidate_count -eq 1 ]] || fail 'More than one possible Hype document was found. Extract this archive manually to choose the correct document.'

# Hype packages should contain ordinary files and directories. Reject links
# and special files inside the package rather than publishing an unexpected
# structure. Links elsewhere in the archive (e.g. an alias) are ignored.
if ! unusual=$(/usr/bin/find "$candidate" \( \( ! -type f -a ! -type d \) -o \( -type f -links +1 \) \) -print -quit); then
    fail 'Could not inspect the extracted files.'
fi
[[ -z "$unusual" ]] || fail 'The Hype package contains a link or special file. Use manual recovery only if you trust the archive.'

# Validate the plist syntax, not Hype's proprietary document schema.
if ! /usr/bin/plutil -lint -- "$plist" > /dev/null 2>&1; then
    fail 'The extracted data.plist is invalid. The original document may be damaged.'
fi

# Atomically reserve a new output directory, never overwrite an existing
# document (or the input itself, when it is named X.hype). ditto preserves Mac
# package metadata and includes hidden files.
number=0
while :; do
    if [[ $number -eq 0 ]]; then
        dest="$parent/$base.hype"
    elif [[ $number -eq 1 ]]; then
        dest="$parent/$base (Recovered).hype"
    else
        dest="$parent/$base (Recovered $number).hype"
    fi
    if /bin/mkdir "$dest" 2> /dev/null; then
        reserved=$dest
        break
    fi
    [[ -e "$dest" || -L "$dest" ]] || fail 'Could not create the recovered document. Check available space, folder permissions and that the name is not too long.'
    number=$((number + 1))
    [[ $number -le 10000 ]] || fail 'Too many existing recovery copies.'
done
/usr/bin/ditto "$candidate" "$dest" > /dev/null || fail 'Could not copy the recovered package.'
[[ -f "$dest/${plist##*/}" ]] || fail 'The recovered package did not contain its document data.'
# Normal document permissions (umask 077 made everything owner-only).
/bin/chmod -R u+rwX,go+rX,go-w "$dest" || fail 'Could not set permissions on the recovered package.'
reserved='' # Success: cleanup must not remove the recovered document.
printf '%s' "$dest"
