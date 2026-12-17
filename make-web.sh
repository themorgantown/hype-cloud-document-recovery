#!/bin/bash
# Build dist/web/index.html: the web version of Hype File Recovery, one page with
# the recovery code (Rust compiled to WebAssembly) inside it.
# An optional output directory lets local builds preserve earlier copies.
set -euo pipefail
umask 022
root=$(cd "$(/usr/bin/dirname "$0")" && pwd)
out_dir=${1:-"$root/dist/web"}
out="$out_dir/index.html"
page="$root/Web/page.html"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-"$root/Web/target"}
wasm="$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/hype_file_recovery_web.wasm"

if [[ ! -d "$(rustc --print sysroot)/lib/rustlib/wasm32-unknown-unknown" ]]; then
    printf 'Rust target wasm32-unknown-unknown is not installed. Run: rustup target add wasm32-unknown-unknown\n' >&2
    exit 1
fi
if [[ -e "$out" || -L "$out" ]]; then
    printf 'Already exists, not overwritten: %s\nMove it away yourself, then run this again.\n' "$out" >&2
    exit 1
fi

cargo build --manifest-path "$root/Web/Cargo.toml" --release --target wasm32-unknown-unknown --locked
[[ -s "$wasm" ]] || { printf 'Missing %s\n' "$wasm" >&2; exit 1; }

# Require exactly one occurrence of each marker, alone on its own line.
for marker in '@@WASM_BASE64@@' '@@RECOVERY_WORKER@@' '@@RECOVERY_PAGE@@'; do
    count=$(/usr/bin/grep -xcF "$marker" "$page") || true
    [[ "$count" == 1 ]] || { printf 'Web/page.html must contain the line %s exactly once.\n' "$marker" >&2; exit 1; }
done

tmp=''
# Remove only the temp file created below (directly in dist/web/).
cleanup() {
    [[ -n "$tmp" && "${tmp%/*}" == "$out_dir" && "${tmp##*/}" == .index.html.* && -f "$tmp" && ! -L "$tmp" ]] || return 0
    /bin/rm -f -- "$tmp" || true
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
/bin/mkdir -p "$out_dir"
tmp=$(/usr/bin/mktemp "$out_dir/.index.html.XXXXXXXX")

while IFS= read -r line; do
    case "$line" in
        '@@WASM_BASE64@@') /usr/bin/base64 < "$wasm" | /usr/bin/fold -w 76 ;;
        '@@RECOVERY_WORKER@@') /bin/cat "$root/Web/worker.js" ;;
        '@@RECOVERY_PAGE@@') /bin/cat "$root/Web/page.js" ;;
        *) printf '%s\n' "$line" ;;
    esac
done < "$page" > "$tmp"
/bin/chmod 644 "$tmp"
/bin/mv -n "$tmp" "$out"
[[ -f "$out" && ! -e "$tmp" ]] || { printf 'Could not create %s\n' "$out" >&2; exit 1; }
printf '%s\n' "$out"
