# Changelog

## [Unreleased]

### Added
- `ez --time` / `-t` prints `Time took to execute: ...` to stderr after a run
- VS Code: Run button in the editor title bar and a status bar item;
  `ezscript.showExecutionTime` setting
- Zed: "EzScript: Run file" task and a keybind snippet (`Zed/keymap.json`)

### Changed
- Interpreter speed: variable assignment no longer allocates, scope
  lookups no longer clone `Rc`s, names use a faster hasher, `x += n` on a
  number updates in place, `Flow::Error` is boxed, and the release
  profile uses fat LTO with one codegen unit
- The Arch package version now comes from `Cargo.toml`; its release
  number is `EZSCRIPT_PKGREL` (CI: the workflow run number)

### Added (packaging)
- CI publishes a pacman repository (`ezscript.db` + package) to GitHub
  Pages, so `pacman -Syu` updates the package

### Removed
- macOS release binaries and all macOS references (workflow, docs, keybinding)

## [1.0.0] - 2026-12-03

The interpreter is now **fully native** — no Python involved.

### Changed
- The interpreter is the Rust `ez` binary (crate at the repository
  root); the Python interpreter (`Interpreter/ezscript.py`, the
  `ezscript_lang` package and its test suite) was removed
- The interpreter command is now `ez main.ez` (previously
  `python Interpreter/ezscript.py main.ez`)
- Whole numbers print without a trailing `.0`: `8 / 2` prints `4`
  (the Python interpreter printed `4.0`)
- Dictionary display is EzScript-native: `{"a": 1}`

### Added
- **Rustc-style diagnostics**: every error has a stable code
  (`EZ002`), a message, an underlined span in the source line and a
  `help:` hint on how to fix it; several parse errors are reported in
  one run (recovery between statements) with a rustc-style summary;
  `ez --explain <CODE>` prints the long-form explanation of any code
  (catalog: `docs/ERRORS.md`)
- **Interactive REPL** (`ez` with no file): statements run on Enter,
  blocks finish with an empty line, lone expressions echo their value,
  `help` prints a quick reference
- **Dictionaries**: literals (single- and multi-line), indexing,
  `len`, `keys`, `values`, `contains`, `get`, `remove`
- **Methods**: strings (`upper`, `lower`, `trim`, `split`,
  `contains`, `starts_with`, `ends_with`, `replace`), lists (`append`,
  `pop`, `insert`, `remove`, `index`, `count`, `contains`, `reverse`,
  `sort`, `join`), dictionaries (`keys`, `values`, `contains`, `get`,
  `remove`) — mutating methods change the variable in place, and
  `sort`/`reverse` also return the list so chains like
  `words.split().sort().join(", ")` work
- **Index assignment**: `let items[0] be 9` and `let d["k"] be v`
  (dictionaries add the key), plus `items[0] += 1` — this was a
  top gap in the old interpreter
- **`in` / `not in`** operators (lists, substrings, dictionary keys)
  and **chained comparisons** (`1 less than x less than 10`, each
  operand evaluated once)
- New built-ins: `type`, `sorted`; `--color auto/always/never`,
  `--version`, `--help`
- **GitHub Actions workflow**: tests on every push/PR; release
  binaries for Windows (`ez-windows-x86_64.exe`) and Linux on
  every `v*` tag, attached to a GitHub Release
- Docs: `docs/USAGE.md` (the complete `ez main.ez` guide), `docs/ERRORS.md`
  (the error catalog), refreshed `docs/ROADMAP.md`
- Example updates: `strings.ez` (methods), `lists_dicts.ez`
  (dictionaries, methods, index assignment), new `errors.ez`
- Test suite: 68 tests, including end-to-end runs of `Examples/`
  through the binary

### Fixed
- Multi-line `[...]` / `{...}` literals now parse in the native
  interpreter (matched the Python behavior after the examples
  exposed the gap)
- `return` no longer swallows the next statement's tokens when
  bracketed expressions span lines

### Removed
- The Python interpreter and its 71-test suite (git history keeps
  them; see `docs/IMPROVEMENTS.md` for what the review found)
- The graphics API is not yet available natively: calling
  `createWindow`, `drawCircle`, `onKeyDown`, `keyStates`, ... raises
  `EZ023` with a pointer to the plan (`docs/ROADMAP.md`)

## [0.3.0] - 2026-12-03
- Interpreter restructured into the `ezscript_lang` package; 16
  confirmed bugs fixed (string concatenation of two literals, `**=`,
  natural-language operators corrupting strings, escape order,
  nested `loop_index`, brackets in strings, ...); interpolation in
  every string literal and inside placeholders; 71-test suite;
  working VS Code extension (`extension.js` was missing from the
  repository); Rust starter interpreter in `native/` — see
  `docs/IMPROVEMENTS.md` in the 0.3.0 tree for the full review

## [0.2.3] - 2025-12-30
- `print "hi"` changed to `print("Hi")`; `broadcast` removed;
  `set <variable> to <string>` removed; snippet fixes

## [0.2.2] - 2025-12-30
- Window and graphics API: `createWindow`, `setWindowTitle`,
  `setWindowSize`, `setBackground`, `setWindowIcon`,
  `removeWindowIcon`, `showWindow`, `closeWindow`, `clearWindow`,
  `updateWindow`, `drawCircle`, `drawRectangle`, `drawLine`,
  `drawText`, `loadImage`, `onKeyDown`, `onKeyUp`, `keyStates`

## [0.1.2] - 2025-12-29
- Major bug fixes

## [0.1.1] - 2025-12-28
- Added the Python interpreter; F5 support

## [0.0.3] - 2025-12-28
- Bug fixes

## [0.0.2] - 2025-12-27
- Logo change

## [0.0.1] - 2025-12-27
- Snippet fixes

## [0.0.0] - 2025-12-27
- Initial release with syntax highlighting
