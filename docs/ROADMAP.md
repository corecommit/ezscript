# EzScript roadmap

## Status

Done:

- ✅ **Native interpreter (Rust, std-only)** — the Python interpreter is
  retired; `ez` is a single self-contained binary
  (lexer → parser → AST → tree-walking evaluator)
- ✅ Full language parity with the Python interpreter, plus what it
  lacked: **dictionaries**, **methods** (`xs.append(1)`,
  `name.upper()`), **`in` / `not in`**, **chained comparisons**
  (`1 less than x less than 10`), **index assignment**
  (`let items[0] be 9`, `let d["k"] be v`), errors on too many
  arguments, `sorted()`, `type()`
- ✅ **Rustc-style diagnostics**: stable error codes with underlined
  spans and `help:` hints, multi-error recovery in one run,
  `ez --explain <CODE>`
- ✅ **Interactive REPL** (`ez` with no file): blocks finish with an
  empty line, lone expressions echo their value
- ✅ **CI** ([.github/workflows/build.yml](../.github/workflows/build.yml)):
  tests on every push, release binaries for Windows (.exe), Linux and
  macOS on every `v*` tag
- ✅ Test suite (68 tests) that also runs `Examples/` end to end

Next, in a sensible order:

1. **Write down the language spec** (`docs/SPEC.md`) — grammar, types,
   evaluation order, standard library. Right now "what is EzScript" is
   defined by this implementation; freeze it in writing so future
   changes stay compatible.
2. **Window and graphics API** — the missing feature from the old
   interpreter (currently `EZ023` with a clear message). Pick a thin
   native layer (`winit` + `softbuffer`/`tiny-skia`, or SDL2/raylib
   bindings) and wrap it behind the same names (`createWindow`,
   `drawCircle`, `onKeyDown`, `keyStates`) so old `.ez` programs work.
   This will be the first dependency the crate takes on.
3. **More of the standard library** — string formatting helpers, more
   built-ins (string `min`/`max` over lists, file helpers like
   `exists`/`delete`).
4. **Performance, only if ever needed** — the tree-walker is fast
   enough for a teaching language; if not, compile the AST to a small
   stack VM. None of the lexer/parser work is wasted either way.
5. **Tooling** — an LSP server for the VS Code extension (real
   diagnostics in the editor), `cargo fuzz` on the lexer/parser once
   untrusted `.ez` files matter, a debugger protocol.

## Historical documents

- [IMPROVEMENTS.md](IMPROVEMENTS.md) — the 0.3.0 review of the old
  single-file Python interpreter: every bug that was found (with
  reproductions), fixed, and locked in with tests. The native
  interpreter was built to that bar.
- The old Python interpreter and its test suite were removed in 1.0.0;
  git history keeps them.
