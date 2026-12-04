# Phase 3 Report — MIR: Lowering, Drop Elaboration, Ownership Analyses

Status: **delivered**. `ir check` / `ir run` now run a place-based MIR
pipeline after the HIR front end, and the three analyses promised for
Phase 3 in docs/MEMORY_MODEL.md §9 are live: definite initialization
(IR0390), partial moves (IR0384), and iterator invalidation (IR0502).
`ir run file.ir --emit=mir` dumps the lowered program.

## What was built

### ir-mir crate (~1,400 lines)

**MIR shape** (docs/MEMORY_MODEL.md §3.2): every function and the
top-level chunk are CFGs of basic blocks; statements write at most
one place and read an explicit operand list. Operands are places
(`xs`, `acct.balance`, `xs[i]`), `Copy`/`Move` annotations (a bare
variable of owning type reads as `move` — exactly where the source
moves it), or constants. Structured control flow lowers to
diamonds/loops:

- `if/elseif/else` → cond branch, arm blocks, join
- `while` → header (cond) / body / exit
- `repeat` → body / cond / exit
- numeric `for` → init / header (`i <= limit`) / body / step
  (`i = i + step`) / exit
- iterator `for k, v in ipairs(xs)` → snapshot `t = copy(xs)` +
  counter loop; the iterated root is recoverable from the snapshot
  statement (that is what IR0502 keys on)
- `and`/`or` short-circuit through a branch into a temp
- compound assigns desugar to bin + store

**Drop elaboration**: `drop(x)` is a first-class `Drop(place)`
statement; scope-exit drops are inserted for loop-body locals
(re-dropped each iteration) and all open scopes at `return`/`break`/
`continue`. The analyses (and the Phase 4 MIR interpreter) see drops
as ordinary statements — no hidden liveness.

**Slot discipline**: MIR local ids mirror the HIR tables exactly
(function locals in HIR order, chunk globals in table order), so a
`Res::Local/Global(idx)` resolution is directly a MIR place id. This
surfaced and fixed a real Phase-2 HIR bug: the globals table
accumulated duplicate entries across analysis rounds (loop variables
hoisted once per round), which also explains a spurious
"did you mean" suggestion shift in one UI snapshot.

### The three analyses (docs/MEMORY_MODEL.md §9 targets)

- **IR0390 definite initialization** — forward dataflow to a
  fixpoint; the meet is intersection (initialized on *every* path),
  predecessors without a computed OUT are skipped until they have
  one (this killed a false positive at loop joins: the loop back edge
  arrives before the body's OUT exists). `Drop` un-initializes;
  `SetField`/`SetIndex` initialize their base. Diagnostics carry the
  declaration site and the read site.
- **IR0384 partial moves** — a field moved out of an owning record
  (`local o = r.owner`) marks the record partially moved; a later
  whole-record use (move into a call, assignment, or drop) is an
  error listing the missing fields, with the field-move site and the
  whole-use site labeled. Writing the field back re-initializes it.
  Same-block tracking (path-sensitive joins are Phase 5 NLL work —
  documented, not hidden).
- **IR0502 iterator invalidation** — finds snapshot statements
  (`t = copy(xs)` feeding a `GetIndex` in a loop); computes the
  loop-member blocks (blocks on any cycle through the header);
  any `SetField`/`SetIndex`/`Drop` on the *iterated root* inside
  those blocks is an error with both the loop-read site and the
  mutation site labeled. Mutating a *copy* or a different root is
  correctly allowed (UI case `iterate-copy`).

### Driver

- `ir check` / `ir run` lower and analyze MIR after a clean HIR pass,
  before any execution — the three error classes are now compile-time
  rejections.
- `--emit=mir` (with `run`/`check`) prints the lowered program;
  MIR-level diagnostics still surface (dump happens only on a clean
  lowering).

### Tests

- ir-mir: 14 unit tests — CFG shapes (diamond, while, numeric-for
  with step block, iterator snapshot), drop statements, function
  lowering with params, plus the three analyses' positive/negative
  cases.
- UI corpus: +5 cases (`memory/iterate-and-mutate`,
  `memory/drop-during-iteration` (fires the Phase-2 IR0382 net —
  belt and braces), `memory/partial-move-whole-use`,
  `run-pass/iterate-copy`, `run-pass/class-idiom-mir-checked`) —
  37 total.
- Fuzz smoke: the pipeline now includes MIR lowering + analyses for
  every clean random program (no panics across 200 cases).
- `cargo test --workspace`: **89 passed, 0 failed**.

## Honest limitations

- IR0384 is same-block: a field moved in one block and the whole
  used in another is not yet caught by MIR (the HIR move-checker
  still catches the direct cases; the join-sensitive version is
  Phase 5 NLL work, stated in the code comments).
- IR0390 currently treats `local x` (no initializer) as nil-init
  per SPEC, so the remaining error surface is branch-local
  declarations with initializers used after the join; the dataflow
  is general and the strictness can be dialed up with MIR
  interpreter feedback in Phase 4.
- MIR is analyzed, not executed: the Phase 4 MIR interpreter (with
  differential testing against the Phase 2 tree-walker on this UI
  corpus) is the next step; Cranelift codegen comes after that and
  needs external-dependency approval per the phase plan.
- Borrow *regions* (IR0383/IR0510 full enforcement) are Phase 5;
  the MIR dataflow built here is the foundation they plug into.

## Files

- `crates/ir-mir/` — new crate (lib.rs / lower.rs / analysis.rs /
  printer.rs + tests)
- `crates/ir-driver/` — `--emit=mir`, pipeline wiring, fuzz harness
- `crates/ir-hir/` — globals-truncation fix (round-duplicate entries)
- `docs/MEMORY_MODEL.md` §9, `docs/ARCHITECTURE.md`, `docs/ERRORS.md`
  (36 codes, regenerated), UI corpus +5
