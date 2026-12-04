# Phase 0 Report — Design

Status: **complete**. No compiler code, per the brief. All documents
are in this repository (see links below). Waiting for approval before
Phase 2+; Phase 1 (front end MVP) was also authorized and is reported
in PHASE1_REPORT.md.

## What was produced

| Document | Contents |
|---|---|
| docs/SPEC.md | Full EBNF grammar, type system (int/float/bool/string/nil, records, arrays, enums, optionals), ownership and move rules, drop order, integer/float semantics (overflow panics in all profiles), panics + exit codes, indexing rules (1-based, never silent nil), modules (Phase 7 outline), stdlib outline, unsupported-Lua-features table with replacements |
| docs/SYNTAX.md | Answers to all 10 open questions with recommendations, reasoning, and alternatives considered (Q1 classes-as-namespaces, Q2 `is` + `match`, Q3 `fail`/`try`, Q4 1-based, Q5 closures capture by move/copy + `shared`, Q6 `continue` added, Q7 `#` counts code points, Q8 top-level non-`local` = export, Q9 unsupported table, Q10 second opinion on 0-based), plus **12 full example programs** (P1–P12) |
| docs/MEMORY_MODEL.md | Value model (copy vs owning types), inferred parameter modes table (read/mutate/consume), borrow rules the compiler enforces invisibly, the honest "what this design cannot express" list, deterministic drop rules, per-mode runtime checking (interpreter checked-memory, compiled debug, compiled release), the leak policy with the `shared`-cycle caveat, one-screen guarantee table |
| docs/ARCHITECTURE.md | Crate graph (13 crates), MIR design (places, no first-class refs in MIR), Cranelift-vs-LLVM-vs-C comparison table with the decision and rationale, diagnostics pipeline, testing strategy, EzScript reuse table |
| docs/target-diagnostics/ | **40** target diagnostic files (brief asked for 30+) showing exact intended output: IR0001–IR0010 syntax, IR01xx names, IR03xx types, IR038x moves, IR04xx fields/index/methods, IR05xx borrows, IR06xx runtime, IR0900 ICE |

## Decisions flagged for the user (per rules of engagement)

1. **INDEX_BASE stays 1** (Q4/Q10): the language's promise is "any Lua
   programmer can read it"; `for i = 1, #xs` and `xs[#xs+1] = v`
   idioms survive unchanged. 0-based was considered and rejected;
   argument documented in SYNTAX.md Q10.
2. **`continue` added** (Lua lacks it; we removed `goto`, so it is the
   only structured way to skip an iteration).
3. **Compound assignment `+=` etc. added** (Luau has them).
4. **Int overflow panics in release too**; `math.wrapping_*` is the
   opt-out. Flippable via Iridium.toml.
5. **Errors as values (`fail`/`try`), no `pcall`** — invisible control
   flow is exactly what Iridium removes.
6. **Cranelift first** (as directed); LLVM stays an optional Phase 8
   backend behind a flag if benchmarks show Cranelift's ceiling.

## What is reused from EzScript

Diagnostics renderer skeleton (single-span rustc-style output →
extended to multi-line/multi-label/suggestions/JSON), parser recovery
pattern (statement sync points + error budget), CI workflow skeleton,
Arch packaging skeleton, `--time` flag. The language code itself
(indentation-based, English keywords, dynamically typed) is NOT
reused — nothing fits a Lua-syntax static language. Full table in
ARCHITECTURE.md §7.

## Known open items (deliberately deferred)

- Non-ASCII identifiers (SPEC §13).
- `match` surface syntax is specified (SYNTAX.md Q2) but lands with
  enums in Phase 2.
- Slices `xs[1..n]` undecided (Phase 8).
