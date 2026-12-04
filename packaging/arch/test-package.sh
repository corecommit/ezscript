#!/usr/bin/env bash
# Functional test for the ezscript package's editor-extension automation.
#
# Extracts a built ezscript-*.pkg.tar.zst into a scratch directory and
# exercises the real sync script against fake user homes:
#
#   * Zed (native and Flatpak), VS Code, VS Code Insiders, Cursor installs
#   * nothing is created for editors a user does not have
#   * re-running is a no-op (idempotent)
#   * version upgrades replace the old copy
#   * --all walks the user database
#   * --remove-all and the ezscript.install post_remove hook clean up
#
# Usage: test-package.sh /path/to/ezscript-<version>-<rel>-x86_64.pkg.tar.zst

set -euo pipefail

pkg=${1:?usage: test-package.sh <package.pkg.tar.zst>}
pkg=$(realpath "$pkg")
here=$(cd "$(dirname "$0")" && pwd)

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root=$work/root

echo "== extracting $pkg =="
python3 - "$pkg" "$root" <<'PYEOF'
import sys, io, tarfile, zstandard
pkg, root = sys.argv[1], sys.argv[2]
blob = zstandard.ZstdDecompressor().stream_reader(open(pkg, "rb")).read()
with tarfile.open(fileobj=io.BytesIO(blob)) as tf:
    for m in tf.getmembers():
        if m.name in (".PKGINFO", ".MTREE", ".INSTALL"):
            continue
        tf.extract(m, root)
        if m.isfile() or m.isdir():
            pass
print("extracted package payload")
PYEOF

share=$root/usr/share/ezscript
sync=$root/usr/lib/ezscript/sync-editor-extensions
test -x "$sync" || { echo "FAIL: sync script missing from package"; exit 1; }

# syntax checks first
sh -n "$sync"
sh -n "$root/etc/profile.d/ezscript-editor-extensions.sh"
sh -n "$here/ezscript.install"
echo "syntax checks: OK"

# --- fake homes ---------------------------------------------------------
alice=$work/home/alice   # Zed + Zed flatpak + VS Code + Cursor
bob=$work/home/bob       # no editors at all
carol=$work/home/carol   # only VS Code Insiders

mkdir -p "$alice/.local/share/zed" \
         "$alice/.var/app/dev.zed.Zed/data" \
         "$alice/.vscode" \
         "$alice/.cursor"
mkdir -p "$bob"
mkdir -p "$carol/.vscode-insiders"

run_sync() { # home [extra args...]
    local home=$1
    shift
    EZSCRIPT_SHARE_DIR="$share" sh "$sync" "$@" "$home"
}

echo "== install: alice (Zed, Zed-Flatpak, VS Code, Cursor) =="
run_sync "$alice"

zed_ext=$alice/.local/share/zed/extensions/installed/ezscript
flatpak_ext=$alice/.var/app/dev.zed.Zed/data/zed/extensions/installed/ezscript
vscode_ext=$alice/.vscode/extensions/commit.ezscript-1.0.0
cursor_ext=$alice/.cursor/extensions/commit.ezscript-1.0.0

test -f "$zed_ext/extension.toml"
test -f "$zed_ext/languages/ezscript/highlights.scm"
test -f "$zed_ext/languages/ezscript/brackets.scm"
test -f "$zed_ext/snippets/ezscript.json"
test -f "$zed_ext/grammars/ezscript.wasm"
test -f "$zed_ext/.ezscript-extensions-version"
test -f "$flatpak_ext/extension.toml"
test -f "$flatpak_ext/grammars/ezscript.wasm"
test -f "$vscode_ext/package.json"
test -f "$vscode_ext/extension.js"
test -f "$vscode_ext/syntaxes/ezscript.tmLanguage.json"
test -f "$vscode_ext/snippets/ezscript.json"
test -f "$vscode_ext/.ezscript-extensions-version"
test -f "$cursor_ext/package.json"
echo "alice: Zed native + Flatpak + VS Code + Cursor extensions OK (incl. prebuilt grammar)"

# editors the user does not have must NOT be created
test ! -e "$alice/.vscode-insiders"
test ! -e "$alice/.vscode-oss"
test ! -e "$alice/.windsurf"
echo "alice: no extensions invented for unused editors"

echo "== install: bob (no editors) =="
run_sync "$bob"
test -z "$(ls -A "$bob")"
echo "bob: home untouched"

echo "== install: carol (only VS Code Insiders) =="
run_sync "$carol"
test -f "$carol/.vscode-insiders/extensions/commit.ezscript-1.0.0/package.json"
test ! -e "$carol/.vscode"
echo "carol: only Insiders touched"

echo "== idempotency =="
snapshot() { find "$alice" -printf '%p %s %T@\n' | sort | sha256sum | cut -d' ' -f1; }
before=$(snapshot)
run_sync "$alice"
after=$(snapshot)
test "$before" = "$after"
echo "re-run changed nothing: OK"

echo "== version upgrade =="
printf '0.9.0\n' >"$zed_ext/.ezscript-extensions-version"
mkdir -p "$alice/.vscode/extensions/commit.ezscript-0.9.0"
touch "$alice/.vscode/extensions/commit.ezscript-0.9.0/old-marker"
run_sync "$alice"
# the marker now carries "<version> <payload stamp>" — it must have been
# refreshed, and the redeployed copy must include the prebuilt grammar
case $(cat "$zed_ext/.ezscript-extensions-version") in
    "1.0.0 "*) ;;
    *) echo "FAIL: marker not refreshed to versioned stamp"; exit 1 ;;
esac
test -f "$zed_ext/grammars/ezscript.wasm"
test -f "$vscode_ext/package.json"
test ! -e "$alice/.vscode/extensions/commit.ezscript-0.9.0"
echo "old copies replaced: OK"

echo "== --all over a user database =="
# wipe the extensions first so --all must actually deploy them
rm -rf "$zed_ext" "$flatpak_ext" "$vscode_ext" "$cursor_ext" \
    "$carol/.vscode-insiders/extensions/commit.ezscript-1.0.0"
cat >"$work/passwd" <<EOF
alice:x:1000:1000::/nonexistent-should-be-skipped:/bin/sh
alice:x:1000:1000::$alice:/bin/sh
bob:x:1001:1001::$bob:/bin/sh
carol:x:1002:1002::$carol:/bin/bash
root:x:0:0::$work/root-home:/bin/sh
systemd-machine:x:998:998::/var/lib/foo:/usr/sbin/nologin
EOF
EZSCRIPT_PASSWD_FILE="$work/passwd" EZSCRIPT_SHARE_DIR="$share" sh "$sync" --all
test -f "$zed_ext/extension.toml"
test -f "$flatpak_ext/extension.toml"
test -f "$vscode_ext/package.json"
test -f "$cursor_ext/package.json"
test -f "$carol/.vscode-insiders/extensions/commit.ezscript-1.0.0/package.json"
test -z "$(ls -A "$bob")"
echo "--all: OK (deploys per user; skips system users and missing homes)"

echo "== --remove-all =="
EZSCRIPT_PASSWD_FILE="$work/passwd" EZSCRIPT_SHARE_DIR="$share" sh "$sync" --remove-all
test ! -e "$zed_ext"
test ! -e "$flatpak_ext"
test ! -e "$vscode_ext"
test ! -e "$cursor_ext"
test ! -e "$carol/.vscode-insiders/extensions/commit.ezscript-1.0.0"
test -d "$alice/.local/share/zed"          # editor's own dirs survive
test -d "$alice/.vscode"
echo "--remove-all: OK (editor data untouched)"

echo "== ezscript.install post_remove (inline logic) =="
# reinstall, then run the install hook's own removal function
EZSCRIPT_PASSWD_FILE="$work/passwd" EZSCRIPT_SHARE_DIR="$share" sh "$sync" --all
EZSCRIPT_PASSWD_FILE="$work/passwd" sh -c '. "$0" >/dev/null 2>&1; post_remove' \
    "$here/ezscript.install" >/dev/null
test ! -e "$zed_ext"
test ! -e "$vscode_ext"
echo "post_remove: OK"

echo "== package metadata =="
python3 - "$pkg" <<'PYEOF'
import os, re, sys, io, tarfile, zstandard
pkg = sys.argv[1]
# ezscript-<version>-<rel>-x86_64.pkg.tar.zst -> "<version>-<rel>"
m = re.fullmatch(r"ezscript-(.+)-x86_64\.pkg\.tar\.zst", os.path.basename(pkg))
assert m, "unexpected package file name: " + os.path.basename(pkg)
expected_ver = m.group(1)
blob = zstandard.ZstdDecompressor().stream_reader(open(pkg, "rb")).read()
with tarfile.open(fileobj=io.BytesIO(blob)) as tf:
    names = tf.getnames()
    info = tf.extractfile(".PKGINFO").read().decode()
    install = tf.extractfile(".INSTALL").read().decode()
    assert names[0] == ".PKGINFO", names[0]
    assert ".INSTALL" in names and ".MTREE" in names
    # the version in .PKGINFO must match the file name (CI sets the
    # release number to the workflow run number, so it is not fixed)
    for line in ("pkgname = ezscript", "pkgver = " + expected_ver,
                 "arch = x86_64", "license = MIT"):
        assert line in info.splitlines(), line
    assert "sync-editor-extensions" in install
    for path in ("usr/bin/ez",
                 "usr/share/ezscript/tree-sitter-ezscript/src/parser.c",
                 "usr/share/ezscript/zed-extension/extension.toml",
                 "usr/share/ezscript/zed-extension/grammars/ezscript.wasm",
                 "usr/share/ezscript/vscode-extension/package.json",
                 "usr/lib/ezscript/sync-editor-extensions",
                 "etc/profile.d/ezscript-editor-extensions.sh",
                 "etc/fish/conf.d/ezscript-editor-extensions.fish"):
        assert path in names, path
print("package metadata: OK (%d entries)" % len(names))
PYEOF

echo
echo "ALL PACKAGE TESTS PASSED"
