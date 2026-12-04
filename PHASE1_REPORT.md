# Phase 1 Report — Front End MVP

Status: **delivered, with honestly-scoped cuts** (see "Not finished").

## What was built

A Cargo workspace (zero third-party dependencies, builds offline)
with five crates, 51 passing tests:

| Crate | Lines | Tests | What it does |
|---|---|---|---|
| ir-span | ~200 | 5 | FileId, half-open byte spans, SourceMap with line/col (char-count columns, UTF-8 safe), span join |
| ir-diag | ~700 | 6 | Stable codes (IR0001–IR0900, IRW warnings), Diagnostic values (primary + secondary labels, multi-line spans, notes, helps, machine-applicable suggestions with applicability), rustc-style terminal renderer (colors, NO_COLOR, tty autodetect), JSON renderer for editors/LSP, explain database with `every code has an explanation` unit test |
| ir-lexer | ~700 | 12 | All Lua tokens + `+=` family, `|`, `?`; Lua-style levelled long comments/strings `--[==[`; error recovery (never panics: unterminated strings/comments, bad escapes, malformed numbers, lone `~`, unknown chars all produce diagnostics + best-effort tokens) |
| ir-parser | ~900 | 15 | Recursive descent statements + Pratt expressions with Lua precedence (`^`/`..` right-assoc), spans on every node; MVP grammar: local (with `: type`), assignment incl. compound, if/elseif/else, while, repeat, numeric for, iterator for, function declarations incl. `A.b` / `A:b` methods, table constructors, `type` enum declarations, `is` expressions, `continue`, `drop`; statement-level recovery with error budget (32) — multiple independent errors per run verified by test |
| ir-hir | ~1900 | 13 | Name resolution (block scopes, hoisted functions, namespaces), type inference (records from constructors, arrays, optionals from indexing, function returns via return-type inference, call-site→parameter propagation via multi-round analysis), **inferred parameter modes** (read/mutate/consume via escape analysis: field writes→mutate, table stores/returns→consume), **use-after-move checking** on owning types (records/arrays) including moves through consume-mode call arguments, `copy(x)` validation (IR0383 on copy types), did-you-mean suggestions via edit distance for variables, fields, and methods |

## The vertical slice that works end to end

The brief's golden example passes all checks with **zero diagnostics**
and the correct inferred facts:

```lua
function make_account(owner)          -- owner: read
    return { owner = owner, balance = 0 }
end                                    -- returns { owner: string, balance: int }
function deposit(acct, amount)        -- acct: mutate, amount: read
    acct.balance = acct.balance + amount
end
local a = make_account("Ada")          -- a: { owner: string, balance: int }
deposit(a, 50)                         -- ok: a lent exclusively, still owned after
print(a.balance)
```

And the two headline error cases render exactly as the brief
specified (verified by `renders_rustc_shape` test):

- `local b = a` then `print(a[1])` → `error[IR0382]: 'a' was moved to 'b' ... = help: if you need both, copy it: 'local b = copy(a)'`
- Field typo `a.balnce` → IR0410 with `did you mean 'balance'?`
- Undefined `scroe` → IR0101 suggesting `score`
- `1 + 1.5` → IR0301 int/float mix with per-operand labels

## Commands run (real output)

- `cargo build` — clean, zero third-party deps
- `cargo test` — **51 passed, 0 failed** across ir-span(5) ir-diag(6)
  ir-lexer(12) ir-parser(15) ir-hir(13)
- `git log` — 2 commits on main

## What is NOT finished (and why)

The turn's time budget ran out before the interpreter and CLI. Cut
list, all recoverable from the saved repo:

1. **ir-interp** (AST-walking evaluator) — designed but not written.
   Would consume the same `Analysis` tables; panics (overflow, OOB,
   div-by-zero) as IR06xx Diagnostics rendered through ir-diag.
2. **ir-driver** (`ir check/run/explain/--emit`) — not written. The
   `explain` database and renderers it needs all exist and are
   tested; wiring is straightforward.
3. **UI snapshot harness** (`tests/ui/**` with `.stderr` files) — not
   written. The infra pieces (renderer, diagnostics) are tested with
   inline snapshots instead.
4. **Fuzz targets, CI workflow port, Arch packaging port** — not
   written (EzScript's CI YAML was surveyed and the port plan is in
   ARCHITECTURE.md §7).

## Known wrong-accepts / wrong-rejects (honesty section)

- Wrong-reject: none known in the MVP subset.
- Wrong-accept (Phase 1 simplifications, all documented in
  MEMORY_MODEL.md §9):
  - Borrow conflicts across loops (IR0502 iterator invalidation) are
    NOT yet detected — needs MIR (Phase 3). The diagnostic target
    exists; the check does not.
  - Modes are per-function without interprocedural fixpoint: a
    function called only from another function (never from main) gets
    its param types only if the chain is ≤2 calls deep (the
    multi-round analysis handles the common cases; deep chains keep
    Unknown = unchecked, not wrongly rejected).
  - Closures are parsed but rejected (IR0001-style message) until
    Phase 2.
  - Recursive functions keep Unknown param/return types (no fixpoint
    through cycles) — they type-check loosely rather than wrongly
    reject.
  - `local x` without init is not flow-checked for initialization
    before use (IR0390 target exists; check lands with MIR
    definitely-initialized analysis in Phase 3).

## Recommended next step

Wire `ir-driver` + `ir-interp` (1 short session): `ir check` and
`ir run` over the existing front end, the UI snapshot harness, then
the CI port. After that, Phase 2 (name/type work for enums, `is`
narrowing, `fail`/`try`) as planned.
