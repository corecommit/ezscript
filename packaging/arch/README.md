# Iridium Arch packaging (skeleton — Phase 7)

Ported from EzScript's `packaging/arch/` and renamed for Iridium.
The full pipeline (makepkg, .pkg.tar.zst build without makepkg,
pacman repo on GitHub Pages, editor-extension sync hooks) arrives in
Phase 7 together with the editor extensions themselves.

## Intended layout (Phase 7)

    packaging/arch/PKGBUILD            # builds the `ir` binary + docs
    packaging/arch/iridium.install     # post-install hooks
    packaging/arch/build-package.py    # deterministic .pkg.tar.zst without makepkg
    packaging/arch/test-package.sh     # exercises install hooks against fake homes

## What ships in the package (Phase 7)

- `/usr/bin/ir` — the compiler CLI
- `/usr/share/iridium/examples/*.ir` — the examples from this repo
- `/usr/share/doc/iridium/` — README, SPEC, SYNTAX, MEMORY_MODEL,
  ARCHITECTURE, ERRORS
- tree-sitter grammar + Zed/VS Code extensions (with the sync hooks,
  mirroring EzScript's approach of deploying editor extensions on
  `pacman -U`)

## Why skeleton-only now

Per the phase plan (docs/ARCHITECTURE.md §7), editor extensions and
distribution work happen in Phase 7; the CI workflow carries a
placeholder job so the pipeline shape is exercised from day one.
