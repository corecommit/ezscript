#!/usr/bin/env bash
# Functional test for a built Iridium package.
#
# Extracts the package, checks its metadata and install hook, runs the
# staged compiler, and executes one of the packaged examples.
#
# Usage: test-package.sh /path/to/iridium-<version>-<rel>-x86_64.pkg.tar.zst

set -euo pipefail

pkg=${1:?usage: test-package.sh <package.pkg.tar.zst>}
pkg=$(realpath "$pkg")

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root=$work/root

echo "== extracting $pkg =="
python3 - "$pkg" "$root" <<'PYEOF'
import io, sys, tarfile, zstandard

pkg, root = sys.argv[1], sys.argv[2]
blob = zstandard.ZstdDecompressor().stream_reader(open(pkg, "rb")).read()
with tarfile.open(fileobj=io.BytesIO(blob)) as tf:
    names = tf.getnames()
    assert names[0] == ".PKGINFO", names[0]
    assert len(names) == len(set(names)), "duplicate archive members"
    for required in (".INSTALL", ".MTREE"):
        assert required in names, required
    info = tf.extractfile(".PKGINFO").read().decode()
    install = tf.extractfile(".INSTALL").read().decode()
    for line in (
        "pkgname = iridium",
        "arch = x86_64",
        "license = MIT",
        "url = https://iridium.github.io",
        "optdepend = gcc: link native executables produced by ir build",
    ):
        assert line in info.splitlines(), line
    assert "depend = gcc" not in info.splitlines(), "gcc must not be a hard dependency"
    assert "https://iridium.github.io" in install, "install hook has no docs URL"
    assert ".vscode/extensions" in install, "install hook missing VS Code auto-install"
    assert ".local/share/zed/extensions/installed/iridium" in install, "install hook missing Zed auto-install"
    for m in tf.getmembers():
        if m.name in (".PKGINFO", ".MTREE", ".INSTALL"):
            continue
        tf.extract(m, root)
print("package metadata: OK")
PYEOF

echo "== checking payload =="
test -x "$root/usr/bin/ir"
test -f "$root/usr/share/licenses/iridium/LICENSE"
test -f "$root/usr/share/doc/iridium/README.md"
test -f "$root/usr/share/iridium/examples/hello.ir"
test -f "$root/usr/share/iridium/editors/vscode/package.json"
test -f "$root/usr/share/iridium/editors/vscode/extension.js"
test -f "$root/usr/share/iridium/editors/vscode/syntaxes/iridium.tmLanguage.json"
test -f "$root/usr/share/iridium/editors/zed/extension.toml"
test -f "$root/usr/share/iridium/editors/zed/languages/iridium/config.toml"
test -f "$root/usr/share/iridium/editors/zed/languages/iridium/highlights.scm"
test -f "$root/usr/share/iridium/editors/zed/snippets/iridium.json"

echo "== running staged compiler =="
"$root/usr/bin/ir" --version
"$root/usr/bin/ir" run "$root/usr/share/iridium/examples/hello.ir"

echo
echo "ALL PACKAGE TESTS PASSED"
