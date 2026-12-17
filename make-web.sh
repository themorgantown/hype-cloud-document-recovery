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
marker='@@WASM_BASE64@@'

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

# The marker must be alone on exactly one line of the template.
line=$(/usr/bin/grep -nxF "$marker" "$page" | /usr/bin/cut -d: -f1) || true
[[ "$line" =~ ^[0-9]+$ ]] || { printf 'Web/page.html must contain the line %s exactly once.\n' "$marker" >&2; exit 1; }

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

{
    /usr/bin/head -n $((line - 1)) "$page"
    /usr/bin/base64 < "$wasm" | /usr/bin/fold -w 76
    /usr/bin/tail -n +$((line + 1)) "$page"
} > "$tmp"
/bin/chmod 644 "$tmp"
/bin/mv -n "$tmp" "$out"
[[ -f "$out" && ! -e "$tmp" ]] || { printf 'Could not create %s\n' "$out" >&2; exit 1; }
printf '%s\n' "$out"
