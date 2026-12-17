#!/bin/bash
# Hype File Recovery tests. macOS only, bash 3.2, built-in tools only.
# Everything happens inside one mktemp directory; nothing outside it is touched.
# Usage: Tests/run-tests.sh      Exit status is non-zero if any check fails.
[[ $(/usr/bin/uname -s) == Darwin ]] || { printf 'Run this on a Mac.\n' >&2; exit 1; }
root=$(cd "$(/usr/bin/dirname "$0")/.." && pwd)
helper="$root/Source/recover-hype.sh"
real_sample=${HYPE_REAL_SAMPLE:-"$HOME/Downloads/HypeFiles/300x600_VideoRX_Halfpage 3.hype"}
tmp_parent=${TMPDIR:-/tmp}; tmp_parent=${tmp_parent%/}
T=$(/usr/bin/mktemp -d "$tmp_parent/hype-tests.XXXXXXXX") || exit 1
test_cleanup() { # remove only the directory created above
    [[ -n "$T" && "${T%/*}" == "$tmp_parent" && "${T##*/}" == hype-tests.* && -d "$T" && ! -L "$T" ]] || return 0
    /bin/chmod -R u+rwX "$T" 2> /dev/null; /bin/rm -rf -- "$T"
}
trap test_cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
pass=0; fail=0; skipped=0; n=0
t() { local d=$1; shift; if "$@"; then pass=$((pass + 1)); else fail=$((fail + 1)); printf 'FAIL: %s\n' "$d"; fi; }
note() { printf 'NOTE: %s\n' "$*"; }
section() { printf '== %s\n' "$*"; }

newcase() { n=$((n + 1)); c="$T/c$n"; /bin/mkdir -p "$c/src" "$c/dl"; }
# mkpkg DIR [extra inner file names...]: a small Hype-like package
mkpkg() {
    local d=$1 f; shift
    /bin/mkdir -p "$d/Resources" "$d/Thumbnails"
    printf '<?xml version="1.0" encoding="UTF-8"?>\n<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n<plist version="1.0"><dict><key>k</key><string>v</string></dict></plist>\n' > "$d/data.plist"
    printf 'css' > "$d/Resources/styles.css"; printf '\377\330binary\000' > "$d/Thumbnails/1.jpg"
    printf 'hidden' > "$d/Resources/.hidden"; /bin/mkdir "$d/Resources/emptydir"
    for f in "$@"; do printf 'inner:%s' "$f" > "$d/Resources/$f"; done
}
tar_to() { local arc=$1 dir=$2; shift 2; COPYFILE_DISABLE=1 /usr/bin/tar -cf "$arc" -C "$dir" "$@"; }
tgz_to() { local arc=$1 dir=$2; shift 2; COPYFILE_DISABLE=1 /usr/bin/tar -czf "$arc" -C "$dir" "$@"; }
zip_to() { local arc=$1 dir=$2; shift 2; (cd "$dir" && /usr/bin/zip -qry "$arc" "$@"); }
sha() { /usr/bin/shasum -a 256 < "$1"; }
treesha() { /usr/bin/tar -cf - -C "$1" . 2> /dev/null | /usr/bin/shasum -a 256; }
listing() { /bin/ls -A "$1"; }
run_helper() { out=$(env "${RUNENV[@]}" /bin/bash "$helper" "$@" 2> "$T/err"); rc=$?; err=$(< "$T/err"); }
RUNENV=(X=1)
noleft() { [[ -z $(/usr/bin/find "$1" -maxdepth 1 -name '.hype-recovery.*' -print -quit) ]]; }
leftover() { [[ -n $(/usr/bin/find "$1" -maxdepth 1 -name '.hype-recovery.*' -print -quit) ]]; }
same_tree() { # macOS may rewrite NFC names to NFD, so match paths by lookup (APFS ignores normalization)
    [[ $(cd "$1" && /usr/bin/find . -print0 | /usr/bin/tr -dc '\0' | /usr/bin/wc -c) -eq $(cd "$2" && /usr/bin/find . -print0 | /usr/bin/tr -dc '\0' | /usr/bin/wc -c) ]] || return 1
    (cd "$1" && /usr/bin/find . -print0) | while IFS= read -r -d '' f; do
        [[ -d "$1/$f" && -d "$2/$f" ]] || /usr/bin/cmp -s "$1/$f" "$2/$f" || exit 1
    done
}
modes_ok() { [[ -z $(/usr/bin/find "$1" -type d ! -perm 755 -print -quit) && -z $(/usr/bin/find "$1" -type f ! -perm 644 -print -quit) ]]; }
has_out() { [[ "$out" == "$1" && -d "$1" ]]; }
err_has() { [[ "$err" == *"$1"* ]]; }
contains() { [[ "$1" == *"$2"* ]]; }

# check_ok DESC ARCHIVE SRC_PKG EXPECTED_DEST: success, exact output, same content,
# modes, input untouched, no leftover.
check_ok() {
    local desc=$1 arc=$2 src=$3 want=$4 before after
    before=$(sha "$arc"); run_helper "$arc"; after=$(sha "$arc")
    t "$desc: exit 0 (rc=$rc err=$err)" [ "$rc" -eq 0 ]
    t "$desc: prints $want (got $out)" has_out "$want"
    t "$desc: content identical" same_tree "$src" "$want"
    t "$desc: modes 755/644" modes_ok "$want"
    t "$desc: input byte-identical" [ "$before" == "$after" ]
    t "$desc: no .hype-recovery.* left" noleft "${arc%/*}"
}
# check_fail DESC ARCHIVE MESSAGE_FRAGMENT: failure, message, nothing created or removed
check_fail() {
    local desc=$1 arc=$2 msg=$3 before after l1 l2
    before=$(sha "$arc" 2> /dev/null); l1=$(listing "${arc%/*}"); run_helper "$arc"
    after=$(sha "$arc" 2> /dev/null); l2=$(listing "${arc%/*}")
    t "$desc: exit non-zero" [ "$rc" -ne 0 ]
    t "$desc: message '$msg' (err=$err)" err_has "$msg"
    t "$desc: no output on stdout" [ -z "$out" ]
    t "$desc: input byte-identical" [ "$before" == "$after" ]
    t "$desc: folder unchanged" [ "$l1" == "$l2" ]
}

section 'syntax'
t 'bash -n recover-hype.sh' /bin/bash -n "$helper"
t 'bash -n installer' /bin/bash -n "$root/Install Hype File Recovery.command"
[[ -f "$root/make-release.sh" ]] && t 'bash -n make-release.sh' /bin/bash -n "$root/make-release.sh"
t 'bash -n run-tests.sh' /bin/bash -n "$root/Tests/run-tests.sh"
t 'AppleScript compiles' /usr/bin/osacompile -o "$T/droplet.app" "$root/Source/Hype File Recovery.applescript"

section 'archive formats'
newcase; mkpkg "$c/src/Doc.hype"
tar_to "$c/dl/Plain.hype.pkgf" "$c/src" Doc.hype; check_ok 'plain tar' "$c/dl/Plain.hype.pkgf" "$c/src/Doc.hype" "$c/dl/Plain.hype"
tgz_to "$c/dl/Gz.hype.pkgf" "$c/src" Doc.hype; check_ok 'gzip tar .pkgf' "$c/dl/Gz.hype.pkgf" "$c/src/Doc.hype" "$c/dl/Gz.hype"
cp "$c/dl/Gz.hype.pkgf" "$c/dl/A.hype.tar.gz"; check_ok '.hype.tar.gz' "$c/dl/A.hype.tar.gz" "$c/src/Doc.hype" "$c/dl/A.hype"
cp "$c/dl/Gz.hype.pkgf" "$c/dl/B.hype.tgz"; check_ok '.hype.tgz' "$c/dl/B.hype.tgz" "$c/src/Doc.hype" "$c/dl/B.hype"
cp "$c/dl/Plain.hype.pkgf" "$c/dl/C.hype.tar"; check_ok '.hype.tar' "$c/dl/C.hype.tar" "$c/src/Doc.hype" "$c/dl/C.hype"
zip_to "$c/dl/D.hype.zip" "$c/src" Doc.hype; check_ok '.hype.zip' "$c/dl/D.hype.zip" "$c/src/Doc.hype" "$c/dl/D.hype"
/usr/bin/ditto -c -k --sequesterRsrc --keepParent "$c/src/Doc.hype" "$c/dl/E.hype.zip"; check_ok 'ditto zip with __MACOSX' "$c/dl/E.hype.zip" "$c/src/Doc.hype" "$c/dl/E.hype"
cp "$c/dl/Plain.hype.pkgf" "$c/dl/F.hype"; check_ok '.hype regular file (plain tar) -> (Recovered)' "$c/dl/F.hype" "$c/src/Doc.hype" "$c/dl/F (Recovered).hype"
cp "$c/dl/Gz.hype.pkgf" "$c/dl/G.hype"; check_ok '.hype regular file (gzip tar)' "$c/dl/G.hype" "$c/src/Doc.hype" "$c/dl/G (Recovered).hype"
cp "$c/dl/Plain.hype.pkgf" "$c/dl/H.HYPE.PKGF"; check_ok 'uppercase .HYPE.PKGF' "$c/dl/H.HYPE.PKGF" "$c/src/Doc.hype" "$c/dl/H.hype"

section 'real cloud sample'
if [[ -f "$real_sample" ]]; then
    newcase; cp "$real_sample" "$c/dl/Real.hype"
    before=$(sha "$c/dl/Real.hype"); run_helper "$c/dl/Real.hype"
    t "real sample: exit 0 (err=$err)" [ "$rc" -eq 0 ]
    t 'real sample: output name' [ "$out" == "$c/dl/Real (Recovered).hype" ]
    t 'real sample: data.plist valid' /usr/bin/plutil -lint "$out/data.plist"
    expect=$(/usr/bin/tar -tf "$c/dl/Real.hype" | /usr/bin/grep -v '/$' | /usr/bin/grep -v '\._' | /usr/bin/wc -l | /usr/bin/tr -d ' ')
    got=$(/usr/bin/find "$out" -type f | /usr/bin/wc -l | /usr/bin/tr -d ' ')
    t "real sample: file count ($got) matches archive ($expect)" [ "$got" == "$expect" ]
    t 'real sample: input unchanged' [ "$before" == "$(sha "$c/dl/Real.hype")" ]
    t 'real sample: no leftover' noleft "$c/dl"
else
    skipped=$((skipped + 1)); note "real sample not found, skipped: $real_sample"
fi

section 'wrapper dirs, AppleDouble, __MACOSX'
newcase; mkpkg "$c/src/w/x/49588897"
tar_to "$c/dl/Wrap.hype.pkgf" "$c/src" w; check_ok 'wrapper dirs, odd package name' "$c/dl/Wrap.hype.pkgf" "$c/src/w/x/49588897" "$c/dl/Wrap.hype"
newcase; mkpkg "$c/src/Doc.hype"; /usr/bin/xattr -w com.example.test v "$c/src/Doc.hype/Resources/styles.css"
/usr/bin/tar -cf "$c/dl/Ad.hype.pkgf" -C "$c/src" Doc.hype
t 'archive really has ._ entries' /usr/bin/grep -aq '\._styles.css' "$c/dl/Ad.hype.pkgf"
check_ok 'AppleDouble ._ entries' "$c/dl/Ad.hype.pkgf" "$c/src/Doc.hype" "$c/dl/Ad.hype"
newcase; mkpkg "$c/src/Doc.hype"; mkpkg "$c/src/__MACOSX/Doc.hype"
tar_to "$c/dl/Mac.hype.pkgf" "$c/src" Doc.hype __MACOSX
mv "$c/src/__MACOSX" "$c/__MACOSX_unused"
check_ok '__MACOSX decoy ignored' "$c/dl/Mac.hype.pkgf" "$c/src/Doc.hype" "$c/dl/Mac.hype"

section 'rejections'
newcase; mkpkg "$c/src/A.hype"; mkpkg "$c/src/B.hype"; tar_to "$c/dl/Two.hype.pkgf" "$c/src" A.hype B.hype
check_fail 'two candidates' "$c/dl/Two.hype.pkgf" 'More than one'
newcase; mkpkg "$c/src/Doc.hype"; ln -s Resources "$c/src/Doc.hype/link"; tar_to "$c/dl/Sym.hype.pkgf" "$c/src" Doc.hype
check_fail 'symlink inside package' "$c/dl/Sym.hype.pkgf" 'link or special'
newcase; mkpkg "$c/src/Doc.hype"; ln "$c/src/Doc.hype/data.plist" "$c/src/Doc.hype/hard"; tar_to "$c/dl/Hard.hype.pkgf" "$c/src" Doc.hype
check_fail 'hardlink inside package' "$c/dl/Hard.hype.pkgf" 'link or special'
newcase; mkpkg "$c/src/Doc.hype"; /usr/bin/mkfifo "$c/src/Doc.hype/fifo"; tar_to "$c/dl/Fifo.hype.pkgf" "$c/src" Doc.hype
check_fail 'special file (fifo) inside package' "$c/dl/Fifo.hype.pkgf" 'link or special'
newcase; mkpkg "$c/src/Doc.hype"; ln -s /etc "$c/src/Alias"; tar_to "$c/dl/Alias.hype.pkgf" "$c/src" Doc.hype Alias
check_ok 'symlink OUTSIDE the package is ignored' "$c/dl/Alias.hype.pkgf" "$c/src/Doc.hype" "$c/dl/Alias.hype"
newcase; mkpkg "$c/src/Doc.hype"; rm "$c/src/Doc.hype/data.plist"; tar_to "$c/dl/NoPlist.hype.pkgf" "$c/src" Doc.hype
check_fail 'no data.plist' "$c/dl/NoPlist.hype.pkgf" 'No Hype package'
newcase; mkpkg "$c/src/Doc.hype"; printf 'not a plist' > "$c/src/Doc.hype/data.plist"; tar_to "$c/dl/Bad.hype.pkgf" "$c/src" Doc.hype
check_fail 'invalid data.plist' "$c/dl/Bad.hype.pkgf" 'invalid'

section 'corrupt and odd input'
newcase; mkpkg "$c/src/Doc.hype"; /bin/dd if=/dev/urandom of="$c/src/Doc.hype/Resources/rand.bin" bs=1024 count=2048 2> /dev/null
tgz_to "$c/ok.tgz" "$c/src" Doc.hype; size=$(/usr/bin/stat -f %z "$c/ok.tgz")
/bin/dd if="$c/ok.tgz" of="$c/dl/Trunc.hype.pkgf" bs=1 count=$((size / 2)) 2> /dev/null
check_fail 'truncated gzip' "$c/dl/Trunc.hype.pkgf" 'incomplete or damaged'
tar_to "$c/ok.tar" "$c/src" Doc.hype; size=$(/usr/bin/stat -f %z "$c/ok.tar")
/bin/dd if="$c/ok.tar" of="$c/dl/TruncT.hype.pkgf" bs=1 count=$((size / 2)) 2> /dev/null
check_fail 'truncated plain tar' "$c/dl/TruncT.hype.pkgf" 'Could not extract'
: > "$c/dl/Empty.hype.pkgf"; check_fail 'empty file' "$c/dl/Empty.hype.pkgf" 'No Hype package'
printf 'hello, I am not an archive\n' > "$c/dl/Text.hype.pkgf"; check_fail 'non-archive text' "$c/dl/Text.hype.pkgf" 'Could not extract'
/bin/mkdir "$c/dl/Dir.hype.pkgf"; check_fail 'directory named .pkgf' "$c/dl/Dir.hype.pkgf" 'not a readable local file'
check_fail 'missing file' "$c/dl/Nope.hype.pkgf" 'not a readable local file'
printf x > "$c/dl/Wrong.txt"; check_fail 'wrong extension' "$c/dl/Wrong.txt" 'Select a .hype.pkgf'
printf x > "$c/dl/.hype"; check_fail 'no document name' "$c/dl/.hype" 'no document name'
# a real .hype package folder (with and without trailing slash, as AppleScript passes): left alone, with a message
newcase; mkpkg "$c/dl/Real.hype"; before=$(treesha "$c/dl/Real.hype")
run_helper "$c/dl/Real.hype"
t 'package folder: refused' [ "$rc" -ne 0 ]
t 'package folder: says already a Hype document' err_has 'already a Hype document'
t 'package folder: untouched' [ "$before" == "$(treesha "$c/dl/Real.hype")" ]
t 'package folder: nothing else created' [ "$(listing "$c/dl")" == "Real.hype" ]
run_helper "$c/dl/Real.hype/"
t 'package folder with trailing slash: refused' [ "$rc" -ne 0 ]
t 'package folder with trailing slash: says already a Hype document' err_has 'already a Hype document'
t 'package folder with trailing slash: untouched' [ "$before" == "$(treesha "$c/dl/Real.hype")" ]
t 'package folder with trailing slash: nothing else created' [ "$(listing "$c/dl")" == "Real.hype" ]
newcase; /bin/mkdir "$c/dl/x"; t 'two arguments refused' /bin/bash -c "! /bin/bash '$helper' a b 2>/dev/null"
t 'zero arguments refused' /bin/bash -c "! /bin/bash '$helper' 2>/dev/null"

section 'path traversal'
newcase; mkpkg "$c/src/Doc.hype"; printf evil > "$c/src/evil.txt"
/usr/bin/tar -cPf "$c/dl/Dot.hype.pkgf" -C "$c/src" -s ',^evil.txt,../../evil-dot.txt,' evil.txt Doc.hype
/usr/bin/tar -cPf "$c/dl/Abs.hype.pkgf" -C "$c/src" -s ",^evil.txt,$c/evil-abs.txt," evil.txt Doc.hype
run_helper "$c/dl/Dot.hype.pkgf"; run_helper "$c/dl/Abs.hype.pkgf"
t 'traversal: ../ entry did not escape' test ! -e "$c/evil-dot.txt" -a ! -e "$T/evil-dot.txt"
t 'traversal: absolute entry did not escape' test ! -e "$c/evil-abs.txt"
t 'traversal: nothing outside dl/ created' test -z "$(/usr/bin/find "$T" -name 'evil-*' -print -quit)"
t 'traversal: no leftover' noleft "$c/dl"

section 'collisions'
newcase; mkpkg "$c/src/Doc.hype"; tar_to "$c/dl/Col.hype.pkgf" "$c/src" Doc.hype
run_helper "$c/dl/Col.hype.pkgf"; o1=$out; run_helper "$c/dl/Col.hype.pkgf"; o2=$out; run_helper "$c/dl/Col.hype.pkgf"; o3=$out
t 'collision 1 name' [ "$o1" == "$c/dl/Col.hype" ]
t 'collision 2 name (Recovered)' [ "$o2" == "$c/dl/Col (Recovered).hype" ]
t 'collision 3 name (Recovered 2)' [ "$o3" == "$c/dl/Col (Recovered 2).hype" ]
newcase; mkpkg "$c/src/Doc.hype"; tar_to "$c/dl/Ex.hype.pkgf" "$c/src" Doc.hype
/bin/mkdir "$c/dl/Ex.hype"; printf precious > "$c/dl/Ex.hype/mine.txt"; run_helper "$c/dl/Ex.hype.pkgf"
t 'existing document: recovered next to it' [ "$out" == "$c/dl/Ex (Recovered).hype" ]
t 'existing document untouched' [ "$(listing "$c/dl/Ex.hype")" == mine.txt -a "$(< "$c/dl/Ex.hype/mine.txt")" == precious ]
/bin/ln -s /nonexistent "$c/dl/Ex (Recovered 2).hype"; run_helper "$c/dl/Ex.hype.pkgf"
t 'dangling symlink in the way is skipped, not followed' [ "$out" == "$c/dl/Ex (Recovered 3).hype" ]

section 'permissions'
newcase; mkpkg "$c/src/D.hype"; /bin/chmod 000 "$c/src/D.hype/Resources/emptydir"; /bin/chmod 400 "$c/src/D.hype/Thumbnails/1.jpg"; /bin/chmod 500 "$c/src/D.hype/Resources" "$c/src/D.hype/Thumbnails"
tar_to "$c/dl/Perm.hype.pkgf" "$c/src" D.hype 2> /dev/null; /bin/chmod -R u+rwX "$c/src"
run_helper "$c/dl/Perm.hype.pkgf"
t "mode 000/0500/0400 members extract (rc=$rc err=$err)" [ "$rc" -eq 0 ]
t 'mode 000/0500/0400 members: recovered modes normal' modes_ok "$out"
t 'mode 000/0500/0400 members: no .hype-recovery.* left' noleft "$c/dl"
newcase; mkpkg "$c/src/D.hype"; /bin/chmod 700 "$c/src/D.hype"; /bin/chmod 755 "$c/src/D.hype/Resources"; printf '#!/bin/sh\n' > "$c/src/D.hype/Resources/run.sh"; /bin/chmod 755 "$c/src/D.hype/Resources/run.sh"
tar_to "$c/dl/Ex.hype.pkgf" "$c/src" D.hype; run_helper "$c/dl/Ex.hype.pkgf"
t 'executable file keeps x, group/other can read' [ "$(/usr/bin/stat -f %Lp "$out/Resources/run.sh")" == 755 ]
t 'top folder is 755' [ "$(/usr/bin/stat -f %Lp "$out")" == 755 ]

section 'cleanup and signals'
newcase; mkpkg "$c/src/Doc.hype"; tar_to "$c/dl/DS.hype.pkgf" "$c/src" Doc.hype
run_helper "${c}//dl//DS.hype.pkgf"
t 'double slash path: exit 0' [ "$rc" -eq 0 ]; t 'double slash path: no .hype-recovery.* left' noleft "$c/dl"
newcase; mkpkg "$c/src/Doc.hype"; /bin/dd if=/dev/zero of="$c/src/Doc.hype/Resources/big.bin" bs=1048576 count=500 2> /dev/null
tar_to "$c/dl/Big.hype.pkgf" "$c/src" Doc.hype; /bin/rm "$c/src/Doc.hype/Resources/big.bin"
for sig in INT TERM; do
    before=$(sha "$c/dl/Big.hype.pkgf"); l1=$(listing "$c/dl")
    set -m
    /bin/bash "$helper" "$c/dl/Big.hype.pkgf" > /dev/null 2>&1 &
    pid=$!
    set +m
    i=0; while noleft "$c/dl" && [[ $i -lt 200 ]]; do /bin/sleep 0.02; i=$((i + 1)); done
    kill -$sig "$pid" 2> /dev/null; wait "$pid" 2> /dev/null; rc=$?
    want=$([[ $sig == INT ]] && echo 130 || echo 143)
    if [[ $rc -eq 0 ]]; then
        skipped=$((skipped + 1)); note "SIG$sig arrived after the script finished; cleaning up and skipping"; /bin/rm -rf "$c/dl/Big.hype" "$c/dl/Big (Recovered).hype" 2> /dev/null
    else
        t "SIG$sig: exit status $want (got $rc)" [ "$rc" -eq "$want" ]
        t "SIG$sig: no .hype-recovery.* left" noleft "$c/dl"
        t "SIG$sig: no partial output" [ "$(listing "$c/dl")" == "$l1" ]
        t "SIG$sig: input byte-identical" [ "$before" == "$(sha "$c/dl/Big.hype.pkgf")" ]
    fi
done
# failure paths leave nothing behind (checked inside check_fail/check_ok above); a pre-existing
# folder that merely looks like our staging folder must survive a run
newcase; mkpkg "$c/src/Doc.hype"; tar_to "$c/dl/K.hype.pkgf" "$c/src" Doc.hype
/bin/mkdir "$c/dl/.hype-recovery.KEEPME"; printf keep > "$c/dl/.hype-recovery.KEEPME/f"
run_helper "$c/dl/K.hype.pkgf"
t 'unrelated .hype-recovery.* folder survives a successful run' [ "$(< "$c/dl/.hype-recovery.KEEPME/f")" == keep ]
printf x > "$c/dl/Bad.hype.pkgf"; run_helper "$c/dl/Bad.hype.pkgf"
t 'unrelated .hype-recovery.* folder survives a failed run' [ "$(< "$c/dl/.hype-recovery.KEEPME/f")" == keep ]
# remove_ours guard: exercise the function directly with hostile arguments
eval "$(/usr/bin/sed -n '/^remove_ours()/,/^}/p' "$helper")"
newcase; parent="$c/dl"; base=Doc
/bin/mkdir "$parent/.hype-recovery.AAA" "$parent/Other" "$parent/Doc.hype" "$c/outside.hype"; /bin/ln -s "$c/outside.hype" "$parent/Doc (link).hype"
printf x > "$c/outside.hype/f"; printf x > "$parent/Doc.hype/f"
remove_ours "$c/outside.hype" Doc .hype;           t 'guard: other parent refused' [ -f "$c/outside.hype/f" ]
remove_ours "$parent/Other" Doc .hype;             t 'guard: wrong name refused' [ -d "$parent/Other" ]
remove_ours "" Doc .hype;                          t 'guard: empty path refused' [ -d "$parent" ]
remove_ours "$parent" .hype-recovery. '';          t 'guard: the parent itself refused' [ -d "$parent" ]
remove_ours "$parent/Doc (link).hype" Doc .hype;   t 'guard: symlink refused' [ -f "$c/outside.hype/f" ]
remove_ours "$parent/.hype-recovery.AAA/.." .hype-recovery. ''; t 'guard: .. refused' [ -d "$parent/Other" ]
remove_ours "$parent/Doc.hype" Doc .hype;          t 'guard: matching dir removed' [ ! -e "$parent/Doc.hype" ]
remove_ours "$parent/.hype-recovery.AAA" .hype-recovery. ''; t 'guard: matching staging removed' [ ! -e "$parent/.hype-recovery.AAA" ]

section 'foreign characters (archive names and inner names)'
LF=$'\n'
names=(
  'German äöüß NFC'
  $'French cafe\xcc\x81 NFD'
  'Japanese 日本語ドキュメント'
  'Chinese 中文文档'
  'Korean 한국어 문서'
  'Russian Документ'
  'Arabic مستند عربي'
  'Emoji 📄🎉 doc'
  "single'quote"
  'double"quote'
  'dollar $HOME $(echo pwned) done'
  'back`tick`'
  "new${LF}line"
  '-leading-dash'
  'multiple   spaces  here'
  'multi.dot.name.v1.2'
  '(parens) [brackets] {braces} * ? ;&|<>'
)
long=$(printf 'L%.0s' $(seq 1 245))
names+=("$long")
i=0
for name in "${names[@]}"; do
    i=$((i + 1)); newcase
    mkpkg "$c/src/Doc.hype" "$name.png" "inner $name.txt"
    tar_to "$c/dl/$name.hype.pkgf" "$c/src" Doc.hype
    want="$c/dl/$name.hype"
    label="name #$i"
    run_helper "$c/dl/$name.hype.pkgf"
    t "$label: exit 0 (rc=$rc err=$err)" [ "$rc" -eq 0 ]
    t "$label: exact output path" [ "$out" == "$want" ]
    t "$label: content identical" same_tree "$c/src/Doc.hype" "$want"
    t "$label: only the output was added" [ "$(/usr/bin/find "$c/dl" -mindepth 1 -maxdepth 1 -print0 | /usr/bin/tr -dc '\0' | /usr/bin/wc -c | /usr/bin/tr -d ' ')" -eq 2 ]
    run_helper "$c/dl/$name.hype.pkgf"
    if [[ ${#name} -gt 200 ]]; then
        t "$label: collision with too-long name fails safely" [ "$rc" -ne 0 ]
        t "$label: collision failure leaves no staging folder" noleft "$c/dl"
    else
        t "$label: collision gives (Recovered)" [ "$out" == "$c/dl/$name (Recovered).hype" ]
    fi
done
# the same under the C locale, and an inner name stored as NFC
newcase; mkpkg "$c/src/Doc.hype" 'Bild ü.png' 'ドキュメント.png'; tar_to "$c/dl/Ü ärger.hype.pkgf" "$c/src" Doc.hype
RUNENV=(LC_ALL=C); run_helper "$c/dl/Ü ärger.hype.pkgf"; RUNENV=(X=1)
t "LC_ALL=C: exit 0 (err=$err)" [ "$rc" -eq 0 ]
t 'LC_ALL=C: exact path' [ "$out" == "$c/dl/Ü ärger.hype" ]
t 'LC_ALL=C: content identical' same_tree "$c/src/Doc.hype" "$out"
t 'NFC-spelled inner name still resolves to the recovered file' [ "$(< "$out/Resources/Bild ü.png")" == 'inner:Bild ü.png' ]
nfc=$(/usr/bin/find "$out/Resources" -name 'Bild *.png' | /usr/bin/xxd -p | /usr/bin/tr -d '\n')
if [[ "$nfc" == *c3bc2e706e67* ]]; then note 'inner names keep their original (NFC) bytes'; else note 'inner NFC names are stored as NFD by macOS tar (documented in README LIMITATIONS)'; fi

section 'as the droplet runs it (do shell script, no dialogs)'
newcase; dn=$'D\xc3\xb6c \xe6\x97\xa5\xe6\x9c\xac \'q\' "d" $HOME `x`'
mkpkg "$c/src/Doc.hype" 'ü.png'; tar_to "$c/dl/$dn.hype.pkgf" "$c/src" Doc.hype
osa=$(LC_ALL=en_US.UTF-8 /usr/bin/osascript -e 'on run argv' -e 'return do shell script ("/bin/bash " & quoted form of (item 1 of argv) & " " & quoted form of (item 2 of argv)) without altering line endings' -e 'end run' "$helper" "$c/dl/$dn.hype.pkgf" 2>&1)
t "droplet-style call returns the recovered path (got: $osa)" [ "$osa" == "$c/dl/$dn.hype" ]
t 'droplet-style call: content identical' same_tree "$c/src/Doc.hype" "$c/dl/$dn.hype"
osa=$(LC_ALL=en_US.UTF-8 /usr/bin/osascript -e 'on run argv' -e 'return do shell script ("/bin/bash " & quoted form of (item 1 of argv) & " " & quoted form of (item 2 of argv)) without altering line endings' -e 'end run' "$helper" "$c/dl/Nope.hype.pkgf" 2>&1)
t 'droplet-style call reports errors' contains "$osa" 'not a readable local file'

section 'installer'
newcase; /bin/mkdir -p "$c/p/Source" "$c/home"; cp -p "$root/Install Hype File Recovery.command" "$c/p/"; cp -p "$root/Source/"* "$c/p/Source/"
/usr/bin/xattr -w com.apple.quarantine '0081;00000000;Test;' "$c/p/Source/recover-hype.sh"
app="$c/home/Applications/Hype File Recovery.app"
out=$(HOME="$c/home" /bin/bash "$c/p/Install Hype File Recovery.command" 2>&1 < /dev/null); rc=$?
t "installer: exit 0 (out=$out)" [ "$rc" -eq 0 ]
t 'installer: app exists' [ -d "$app" ]
t 'installer: helper identical to Source' /usr/bin/cmp -s "$root/Source/recover-hype.sh" "$app/Contents/Resources/recover-hype.sh"
t 'installer: helper is executable' [ -x "$app/Contents/Resources/recover-hype.sh" ]
t 'installer: quarantine flag not copied onto helper' [ -z "$(/usr/bin/xattr "$app/Contents/Resources/recover-hype.sh" | /usr/bin/grep -F com.apple.quarantine)" ]
t 'installer: codesign verifies' /usr/bin/codesign --verify "$app"
ver=$(grep -m1 '^version=' "$root/make-release.sh" | cut -d= -f2)
t 'installer: bundle identifier' [ "$(/usr/bin/plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")" == local.hypefilerecovery ]
t 'installer: version keys' [ "$(/usr/bin/plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")" == "$ver" -a "$(/usr/bin/plutil -extract CFBundleVersion raw "$app/Contents/Info.plist")" == "$ver" ]
t 'installer: nothing left in ~/Applications but the app' [ "$(listing "$c/home/Applications")" == "Hype File Recovery.app" ]
before=$(treesha "$app")
/bin/mkdir "$c/home/Applications/.hype-install.KEEPME"
out=$(HOME="$c/home" /bin/bash "$c/p/Install Hype File Recovery.command" 2>&1 < /dev/null); rc=$?
t 'installer: refuses when the app exists' [ "$rc" -ne 0 ]
t 'installer: tells how to update' contains "$out" 'drag the old app to the Trash, then run the installer again'
t 'installer: existing app untouched' [ "$before" == "$(treesha "$app")" ]
t 'installer: unrelated .hype-install.* folder survives' [ -d "$c/home/Applications/.hype-install.KEEPME" ]
# failed build cleans its own staging folder only
/bin/rmdir "$c/home/Applications/.hype-install.KEEPME"; /bin/mv "$app" "$c/home/old.app"
printf 'this is not valid AppleScript )(' > "$c/p/Source/Hype File Recovery.applescript"
/bin/mkdir "$c/home/Applications/.hype-install.KEEPME"
out=$(HOME="$c/home" /bin/bash "$c/p/Install Hype File Recovery.command" 2>&1 < /dev/null); rc=$?
t 'installer: failed build exits non-zero' [ "$rc" -ne 0 ]
t 'installer: failed build leaves no staging folder of its own' [ "$(listing "$c/home/Applications")" == ".hype-install.KEEPME" ]
# remove guard in the installer
eval "$(/usr/bin/sed -n '/^cleanup()/,/^}/p' "$root/Install Hype File Recovery.command")"
app_dir="$c/home/Applications"; work="$c/home/old.app"; cleanup; t 'installer guard: other parent refused' [ -d "$c/home/old.app" ]
work="$app_dir/.hype-install.KEEPME"; cleanup; t 'installer guard: matching staging removed' [ ! -e "$work" ]
work="$app_dir"; cleanup; t 'installer guard: parent itself refused' [ -d "$app_dir" ]

section 'release zip'
if [[ -f "$root/make-release.sh" ]]; then
    newcase; r="$c/repo"; /bin/mkdir -p "$r/Source" "$r/Tests" "$r/dist"
    cp -p "$root/README.md" "$root/CHANGES.txt" "$root/Install Hype File Recovery.command" "$root/make-release.sh" "$r/"
    cp -p "$root/Source/"* "$r/Source/"; printf x > "$r/.DS_Store"; printf x > "$r/Source/.DS_Store"; printf x > "$r/Tests/run-tests.sh"; printf old > "$r/dist/old.zip"
    /bin/mkdir "$r/dist/.release-staging.KEEPME"
    out=$(/bin/bash "$r/make-release.sh" 2>&1); rc=$?
    zip="$r/dist/Hype File Recovery $ver.zip"
    t "release: exit 0 (out=$out)" [ "$rc" -eq 0 ]
    t 'release: prints zip path' [ "$out" == "$zip" ]
    t 'release: zip exists' [ -f "$zip" ]
    t 'release: only the zip was added to dist/' [ "$(listing "$r/dist")" == "$(printf '.release-staging.KEEPME\nHype File Recovery %s.zip\nold.zip' "$ver")" ]
    t 'release: unrelated files in dist/ untouched' [ "$(< "$r/dist/old.zip")" == old -a -d "$r/dist/.release-staging.KEEPME" ]
    zsha=$(sha "$zip"); out=$(/bin/bash "$r/make-release.sh" 2>&1); rc=$?
    t 'release: refuses to overwrite an existing zip' [ "$rc" -ne 0 -a "$zsha" == "$(sha "$zip")" ]
    /bin/mkdir "$c/x"; /usr/bin/ditto -x -k "$zip" "$c/x"
    z="$c/x/Hype File Recovery $ver"
    t 'release: expected contents' [ "$(cd "$z" && /usr/bin/find . | LC_ALL=C /usr/bin/sort | /usr/bin/tr '\n' ' ')" == ". ./CHANGES.txt ./Install Hype File Recovery.command ./README.md ./Source ./Source/Hype File Recovery.applescript ./Source/recover-hype.sh " ]
    t 'release: no Tests, dist or .DS_Store' test -z "$(/usr/bin/find "$c/x" \( -name Tests -o -name dist -o -name .DS_Store -o -name __MACOSX \) -print -quit)"
    t 'release: installer keeps its executable bit' [ -x "$z/Install Hype File Recovery.command" ]
    t 'release: helper keeps its executable bit' [ -x "$z/Source/recover-hype.sh" ]
    out=$(HOME="$c/home2" /bin/bash "$z/Install Hype File Recovery.command" 2>&1 < /dev/null); rc=$?
    t "release: installs from the extracted zip (out=$out)" [ "$rc" -eq 0 -a -d "$c/home2/Applications/Hype File Recovery.app" ]
    # version mismatch is refused, and nothing is written
    printf 'Hype File Recovery 9.9\n' > "$r/CHANGES.txt"; /bin/mv "$zip" "$c/oldzip"
    out=$(/bin/bash "$r/make-release.sh" 2>&1); rc=$?
    t 'release: version mismatch refused' [ "$rc" -ne 0 -a ! -e "$zip" ]
    # remove guard in make-release
    eval "$(/usr/bin/sed -n '/^cleanup()/,/^}/p' "$r/make-release.sh")"
    dist="$r/dist"; stage="$r"; cleanup; t 'release guard: other parent refused' [ -d "$r/Source" ]
    stage="$dist/.release-staging.KEEPME"; cleanup; t 'release guard: matching staging removed' [ ! -e "$stage" ]
    stage="$dist"; cleanup; t 'release guard: dist itself refused' [ -d "$dist" ]
else
    skipped=$((skipped + 1)); note 'make-release.sh not present, release tests skipped'
fi

printf '\nPassed: %d  Failed: %d  Skipped: %d\n' "$pass" "$fail" "$skipped"
[[ $fail -eq 0 ]]
