#!/usr/bin/env python3
"""Build the ezscript Arch package (`.pkg.tar.zst`) without makepkg.

Mirrors `packaging/arch/PKGBUILD` (same staging layout), for machines that
have cargo and python3 + zstandard but no pacman/makepkg. The result is
byte-deterministic: every entry is owned by root:root and all mtimes and the
builddate are pinned to a fixed source date.

Usage:
    python3 packaging/arch/build-package.py [--out DIR]

The version comes from Cargo.toml. The release number defaults to 2 and
can be overridden with EZSCRIPT_PKGREL (CI sets it to the workflow run
number, so every published build is newer than the last and
`pacman -Syu` picks it up).

Requires: cargo (with the rust toolchain), python3-zstandard, strip.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import io
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

try:
    import zstandard
except ImportError:
    sys.exit("python module 'zstandard' is required (pip install zstandard)")

REPO = Path(__file__).resolve().parent.parent.parent
PKGBUILD = REPO / "packaging" / "arch"

PKGNAME = "ezscript"


def _cargo_version() -> str:
    text = (REPO / "Cargo.toml").read_text()
    match = re.search(r'^version\s*=\s*"([^"]+)"', text, re.MULTILINE)
    if not match:
        sys.exit("could not find the package version in Cargo.toml")
    return match.group(1)


PKGVER = _cargo_version()
PKGREL = os.environ.get("EZSCRIPT_PKGREL", "2")
if not PKGREL.isdigit():
    sys.exit(f"EZSCRIPT_PKGREL must be a whole number, got {PKGREL!r}")
ARCH = "x86_64"
PKGDESC = (
    "EzScript: a beginner-friendly, English-like interpreted language — "
    "native interpreter and editor extensions for Zed and VS Code"
)
URL = "https://github.com/corecommit/ezscript"
# Fixed source date keeps the build reproducible.
SOURCE_DATE = dt.datetime(2026, 12, 3, tzinfo=dt.timezone.utc)
EPOCH = int(SOURCE_DATE.timestamp())


def run(cmd: list[str], **kw) -> None:
    print("+", " ".join(str(c) for c in cmd), flush=True)
    subprocess.run([str(c) for c in cmd], check=True, **kw)


def copy_dir(src: Path, dst: Path, skip: set[str] = set()) -> None:
    for path in sorted(src.rglob("*")):
        rel = path.relative_to(src)
        if any(part in skip for part in rel.parts):
            continue
        target = dst / rel
        if path.is_symlink():
            # only the grammar's `queries` symlink exists; skipped explicitly
            raise SystemExit(f"unexpected symlink in payload: {path}")
        if path.is_dir():
            target.mkdir(parents=True, exist_ok=True)
        else:
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(path, target)


def install_file(src: Path, dst: Path, mode: int) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src, dst)
    os.chmod(dst, mode)


def stage(pkgroot: Path, binary: Path) -> list[tuple[Path, str, int]]:
    """Stage the package filesystem; returns [(path-in-pkgroot, arcname, mode)]."""
    install_file(binary, pkgroot / "usr/bin/ez", 0o755)

    entries: list[tuple[Path, str, int]] = []

    def add(path: Path, arc: str, mode: int) -> None:
        entries.append((path, arc, mode))

    add(pkgroot / "usr/bin/ez", "usr/bin/ez", 0o755)

    # examples
    examples = sorted((REPO / "Examples").glob("*.ez"))
    exdir = pkgroot / "usr/share/ezscript/examples"
    exdir.mkdir(parents=True, exist_ok=True)
    for ex in examples:
        install_file(ex, exdir / ex.name, 0o644)
        add(exdir / ex.name, f"usr/share/ezscript/examples/{ex.name}", 0o644)

    # docs + license
    for name in ("README.md", "docs/USAGE.md", "docs/ERRORS.md", "docs/ROADMAP.md"):
        install_file(REPO / name, pkgroot / "usr/share/doc/ezscript" / Path(name).name, 0o644)
        add(pkgroot / "usr/share/doc/ezscript" / Path(name).name,
            f"usr/share/doc/ezscript/{Path(name).name}", 0o644)
    install_file(REPO / "LICENSE", pkgroot / "usr/share/licenses/ezscript/LICENSE", 0o644)
    add(pkgroot / "usr/share/licenses/ezscript/LICENSE", "usr/share/licenses/ezscript/LICENSE", 0o644)

    # tree-sitter grammar sources (the prebuilt wasm Zed loads ships in
    # Zed/grammars/, staged with the Zed extension below); the `queries`
    # symlink is a dev-checkout convenience only and is not shipped
    grammar = pkgroot / "usr/share/ezscript/tree-sitter-ezscript"
    copy_dir(REPO / "tree-sitter-ezscript", grammar, skip={"queries"})
    for path in sorted(grammar.rglob("*")):
        arc = "usr/share/ezscript/tree-sitter-ezscript/" + str(path.relative_to(grammar))
        mode = 0o755 if path.is_dir() else 0o644
        os.chmod(path, mode)
        if path.is_file():
            add(path, arc, mode)

    # Zed extension
    zed = pkgroot / "usr/share/ezscript/zed-extension"
    copy_dir(REPO / "Zed", zed)
    for path in sorted(zed.rglob("*")):
        arc = "usr/share/ezscript/zed-extension/" + str(path.relative_to(zed))
        mode = 0o755 if path.is_dir() else 0o644
        os.chmod(path, mode)
        if path.is_file():
            add(path, arc, mode)

    # VS Code extension
    vscode = pkgroot / "usr/share/ezscript/vscode-extension"
    copy_dir(REPO / "Extension", vscode)
    for path in sorted(vscode.rglob("*")):
        arc = "usr/share/ezscript/vscode-extension/" + str(path.relative_to(vscode))
        mode = 0o755 if path.is_dir() else 0o644
        os.chmod(path, mode)
        if path.is_file():
            add(path, arc, mode)

    # extension sync machinery
    install_file(PKGBUILD / "sync-editor-extensions",
                 pkgroot / "usr/lib/ezscript/sync-editor-extensions", 0o755)
    add(pkgroot / "usr/lib/ezscript/sync-editor-extensions",
        "usr/lib/ezscript/sync-editor-extensions", 0o755)
    install_file(PKGBUILD / "profile.d/ezscript-editor-extensions.sh",
                 pkgroot / "etc/profile.d/ezscript-editor-extensions.sh", 0o644)
    add(pkgroot / "etc/profile.d/ezscript-editor-extensions.sh",
        "etc/profile.d/ezscript-editor-extensions.sh", 0o644)
    install_file(PKGBUILD / "fish/ezscript-editor-extensions.fish",
                 pkgroot / "etc/fish/conf.d/ezscript-editor-extensions.fish", 0o644)
    add(pkgroot / "etc/fish/conf.d/ezscript-editor-extensions.fish",
        "etc/fish/conf.d/ezscript-editor-extensions.fish", 0o644)

    return entries


def dir_modes(pkgroot: Path, entries: list[tuple[Path, str, int]]) -> dict[str, int]:
    """Arcname -> mode for every directory implied by the file entries."""
    dirs: dict[str, int] = {}
    for _, arc, _ in entries:
        parts = arc.split("/")
        for i in range(1, len(parts)):
            dirs["/".join(parts[:i])] = 0o755
    dirs["usr/share/ezscript/examples"] = 0o755
    return dirs


def pkginfo(pkgroot: Path) -> str:
    # size = total bytes of payload files, rounded up per 1K block like du -sk
    size = 0
    for path in pkgroot.rglob("*"):
        if path.is_file():
            size += (path.stat().st_size + 1023) // 1024 * 1024
        elif path.is_dir():
            size += 4096
    lines = [
        f"pkgname = {PKGNAME}",
        f"pkgbase = {PKGNAME}",
        f"pkgver = {PKGVER}-{PKGREL}",
        f"pkgdesc = {PKGDESC}",
        f"url = {URL}",
        f"builddate = {EPOCH}",
        "packager = Unknown Packager",
        f"size = {size}",
        f"arch = {ARCH}",
        "license = MIT",
        "depend = glibc",
    ]
    return "\n".join(lines) + "\n"


def mtree(pkgroot: Path, meta: list[str]) -> str:
    """Generate an .MTREE (mtree format) over the package contents."""

    def digest(path: Path) -> tuple[str, str]:
        data = path.read_bytes()
        return (hashlib.md5(data).hexdigest(), hashlib.sha256(data).hexdigest())

    lines = ["#mtree"]

    def emit_dir(arc: str) -> None:
        lines.append(f"./{arc} type=dir uid=0 gid=0 mode=755 time={EPOCH}.000000000")

    def emit_file(arc: str, path: Path) -> None:
        md5, sha = digest(path)
        lines.append(
            f"./{arc} type=file uid=0 gid=0 mode=644 "
            f"size={path.stat().st_size} time={EPOCH}.000000000 "
            f"md5digest={md5} sha256digest={sha}"
        )

    # directories first (like bsdtar walks the tree), then files, sorted
    seen_dirs: set[str] = set()
    file_arcs: list[tuple[str, Path]] = []
    for arc in meta + sorted(
        str(p.relative_to(pkgroot)) for p in pkgroot.rglob("*") if p.is_file()
    ):
        parts = arc.split("/")
        for i in range(1, len(parts)):
            d = "/".join(parts[:i])
            if d not in seen_dirs:
                seen_dirs.add(d)
                emit_dir(d)
        path = pkgroot / arc
        if path.is_file():
            file_arcs.append((arc, path))
    for arc, path in sorted(file_arcs):
        emit_file(arc, path)
    return "\n".join(lines) + "\n"


def make_tar(pkgroot: Path, meta: dict[str, str], out: Path) -> None:
    """Deterministic .pkg.tar.zst: metadata first, then payload, sorted."""
    arcs: list[str] = sorted(
        str(p.relative_to(pkgroot)) for p in pkgroot.rglob("*") if p.is_file()
    )
    order = [".PKGINFO", ".INSTALL", ".MTREE"] + arcs

    cctx = zstandard.ZstdCompressor(level=19)
    with open(out, "wb") as raw:
        with cctx.stream_writer(raw, closefd=False) as zfh:
            with tarfile.open(fileobj=zfh, mode="w|", format=tarfile.GNU_FORMAT) as tf:
                for arc in order:
                    path = pkgroot / arc
                    ti = tarfile.TarInfo(arc)
                    st = path.stat()
                    ti.size = st.st_size
                    ti.mtime = EPOCH
                    ti.uid = 0
                    ti.gid = 0
                    ti.uname = "root"
                    ti.gname = "root"
                    ti.mode = 0o755 if arc == "usr/bin/ez" or arc.endswith(
                        "/sync-editor-extensions") else 0o644
                    ti.type = tarfile.REGTYPE
                    with open(path, "rb") as fh:
                        tf.addfile(ti, fh)


def verify(out: Path, expected_files: list[str]) -> None:
    # read the whole package into memory so members can be checked in any
    # order (streaming tar access cannot seek backwards)
    blob = zstandard.ZstdDecompressor().stream_reader(open(out, "rb")).read()
    digests: dict[str, tuple[str, int]] = {}
    with tarfile.open(fileobj=io.BytesIO(blob), mode="r:") as tf:
        for member in tf.getmembers():
            f = tf.extractfile(member)
            data = f.read() if f else b""
            digests[member.name] = (hashlib.sha256(data).hexdigest(), member.size)
            assert member.uid == 0 and member.gid == 0, member.name
        mtree_data = tf.extractfile(".MTREE").read().decode()
        first = tf.getmembers()[0].name
        assert first == ".PKGINFO", f"first entry is {first}, expected .PKGINFO"

    for name in expected_files:
        assert name in digests, f"missing in package: {name}"
    # cross-check .MTREE sha256 digests and sizes against the tar contents
    checked = 0
    for line in mtree_data.splitlines()[1:]:
        name = line.split()[0][2:]  # strip leading ./
        fields = dict(p.split("=", 1) for p in line.split()[1:] if "=" in p)
        if fields.get("type") != "file":
            continue
        sha, size = digests[name]
        assert fields["sha256digest"] == sha, f"mtree sha256 mismatch: {name}"
        assert int(fields["size"]) == size, f"mtree size mismatch: {name}"
        checked += 1
    print(f"verified: {len(digests)} entries, {checked} mtree digests OK")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=str(REPO.parent / "download"))
    ap.add_argument("--skip-tests", action="store_true")
    args = ap.parse_args()

    # 1. build + test
    env = os.environ.copy()
    run(["cargo", "build", "--release", "--locked"], cwd=REPO, env=env)
    if not args.skip_tests:
        run(["cargo", "test", "--release", "--locked"], cwd=REPO, env=env)
    binary = REPO / "target/release/ez"
    assert binary.exists(), "interpreter binary missing"
    assert (REPO / "Zed" / "grammars" / "ezscript.wasm").exists(), (
        "Zed/grammars/ezscript.wasm missing — Zed loads an installed "
        "extension's grammar from this prebuilt file; build it with "
        "scripts/build-grammar-wasm.sh"
    )

    with tempfile.TemporaryDirectory(prefix="ezscript-pkg-") as tmp:
        tmpdir = Path(tmp)
        stripped = tmpdir / "ez"
        shutil.copy2(binary, stripped)
        run(["strip", str(stripped)])

        pkgroot = tmpdir / "pkgroot"
        pkgroot.mkdir()
        entries = stage(pkgroot, stripped)

        # 2. metadata files
        install_text = (PKGBUILD / "ezscript.install").read_text()
        (pkgroot / ".INSTALL").write_text(install_text)
        os.utime(pkgroot / ".INSTALL", (EPOCH, EPOCH))
        (pkgroot / ".PKGINFO").write_text(pkginfo(pkgroot))
        os.utime(pkgroot / ".PKGINFO", (EPOCH, EPOCH))
        meta_arcs = sorted(
            str(p.relative_to(pkgroot)) for p in pkgroot.rglob(".*") if p.is_file()
        )  # .INSTALL, .PKGINFO
        (pkgroot / ".MTREE").write_text(
            mtree(pkgroot, [a for a in meta_arcs if a != ".MTREE"])
        )
        os.utime(pkgroot / ".MTREE", (EPOCH, EPOCH))

        # 3. E2E: run the staged interpreter on every example
        e2e_dir = tmpdir / "e2e"
        e2e_dir.mkdir()
        staged_ez = pkgroot / "usr/bin/ez"
        version = subprocess.run([str(staged_ez), "--version"], capture_output=True, text=True)
        assert version.returncode == 0, version.stderr
        print(f"staged ez --version: {version.stdout.strip()}")
        for ex in sorted(pkgroot.glob("usr/share/ezscript/examples/*.ez")):
            run([str(staged_ez), str(ex)], cwd=e2e_dir)
        print("E2E: all staged examples ran OK")

        # 4. package
        outdir = Path(args.out)
        outdir.mkdir(parents=True, exist_ok=True)
        out = outdir / f"{PKGNAME}-{PKGVER}-{PKGREL}-{ARCH}.pkg.tar.zst"
        make_tar(pkgroot, {}, out)

        expected = [arc for _, arc, _ in entries] + [".PKGINFO", ".INSTALL", ".MTREE"]
        verify(out, expected)

        size = out.stat().st_size
        sha = hashlib.sha256(out.read_bytes()).hexdigest()
        print()
        print(f"package : {out}")
        print(f"size    : {size} bytes")
        print(f"sha256  : {sha}")

    return 0


if __name__ == "__main__":
    sys.exit(main())
