# Iridium Arch Linux packaging

Builds `iridium-<version>-<pkgrel>-x86_64.pkg.tar.zst`, which installs:

- `/usr/bin/ir` — the compiler
- `/usr/share/iridium/examples/` — the `.ir` example programs
- `/usr/share/doc/iridium/` — README and the design/usage docs
- `/usr/share/licenses/iridium/LICENSE`
- an install hook that points users at <https://iridium.github.io>

`gcc` is an **optional** dependency: only `ir build` needs a C linker.
`ir run`, `ir check`, `ir fmt` and `ir repl` work without any compiler
installed.

## Build with makepkg (Arch)

```bash
cd packaging/arch
makepkg -si
```

## Build without makepkg (any distro / CI)

```bash
python3 -m pip install zstandard
python3 packaging/arch/build-package.py --out dist
bash packaging/arch/test-package.sh dist/*.pkg.tar.zst
```

The version comes from `Cargo.toml`; `IRIDIUM_PKGVER` overrides it (CI
sets it from the release tag) and `IRIDIUM_PKGREL` overrides the release
number. The package is byte-deterministic.

CI publishes the package with the Linux/Windows archives on every `v*`
tag.
