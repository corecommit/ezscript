# Iridium

## Quick start

```bash
cargo build --release -p ir-driver          # builds the `ir` compiler
./target/release/ir run examples/stdlib.ir  # run in the checked interpreter
./target/release/ir build hello.ir -o hello # compile to a native executable
./hello
```

The language: Lua-flavored surface, statically checked, ownership and
parameter modes inferred. Standard library: `string`, `math`, `table`
namespaces — dotted (`string.upper(s)`) or method form (`s.upper()`).
Modules: `local M = require("./util")` — a file is a module, top-level
non-`local` is exported. See `docs/SPEC.md`, `docs/USAGE.md` and
`examples/`.

**Lua's syntax. Rust's guarantees.** A statically-typed, memory-safe
language a Lua programmer can read without learning new notation —
underneath, the compiler enforces ownership, moves, borrowing with
non-lexical lifetimes, deterministic drop, checked `nil`, errors as
values, and exhaustiveness. All of it **inferred**: no `&`, `&mut`,
`'a`, `Box`, `unwrap` or `impl` anywhere in the surface language.

```lua
-- No annotations needed. The compiler infers types, and infers that
-- `acct` is changed in place by `deposit` (exclusive borrow, not a move).
function make_account(owner)
    return { owner = owner, balance = 0 }
end

function deposit(acct, amount)
    acct.balance = acct.balance + amount
end

local a = make_account("Ada")
deposit(a, 50)
print(a.balance)                        -- 50
```

Status: **Phases 0–4 complete** — design docs, front end (types,
inferred parameter modes, move checking), a checked-memory
tree-walking interpreter, and a MIR tier with drop elaboration,
static ownership analyses (IR0390/IR0384/IR0502), and an executable
MIR interpreter pinned to the tree-walker by differential tests
(`ir run --backend=mir`). See PHASE0_REPORT.md … PHASE4_REPORT.md.

## Repository layout

```
crates/
  ir-span     source map, byte spans, line/col      [done, 5 tests]
  ir-diag     codes, labels, notes, suggestions,     [done, 6 tests]
              rustc-style terminal + JSON renderers,
              explain database
  ir-lexer    Lua tokens, long comments, recovery    [done, 12 tests]
  ir-parser   recursive descent + Pratt, recovery    [done, 15 tests]
  ir-hir      resolution, inference, parameter       [done, 13 tests]
              modes, use-after-move checking
  ir-mir      MIR lowering + analyses + interpreter  [done, 26 tests]
  ir-interp   checked-memory interpreter             [done, 17 tests]
  ir-driver   the `ir` CLI (run/check/explain)       [done, UI+fuzz]
docs/        SPEC.md SYNTAX.md MEMORY_MODEL.md
             ARCHITECTURE.md target-diagnostics/ (40 files)
```

## Building

```
cargo build && cargo test    # 104 tests, zero third-party dependencies
IRR_UI_BLESS=1 cargo test    # regenerate UI snapshots
```

## Trying it

```
cargo run -q -- ir run examples/hello.ir     # 50
cargo run -q -- ir check examples/class.ir --show-modes
cargo run -q -- ir explain IR0382
cargo run -q -- ir run examples/panics.ir    # rustc-style panic, exit 101
cargo run -q -- ir run examples/hello.ir --emit=mir   # lowered MIR dump
cargo run -q -- ir run examples/sieve.ir --backend=mir  # execute on the MIR tier
cargo run -q -- ir build examples/sieve.ir -o sieve && ./sieve   # native code (Cranelift)
cargo run -q -- ir fmt examples/ownership.ir     # format in place
cargo run -q -- ir repl                          # interactive REPL
./scripts/bench.sh                               # 3-tier benchmarks + output check
```

## Design docs

- SPEC.md — grammar (EBNF), types, ownership, drop order, panics
- SYNTAX.md — the 10 open questions answered + 12 example programs
- MEMORY_MODEL.md — guarantees per mode, leak policy, honest limits
- ARCHITECTURE.md — crate graph, MIR design, backend choice
- target-diagnostics/ — 40 exact intended outputs for common mistakes
