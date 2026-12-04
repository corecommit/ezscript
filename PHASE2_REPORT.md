# Phase 2 Report — Checked-Memory Interpreter + CLI + Test Harness

Status: **delivered**. The compiler is now a usable vertical slice:
`ir check` and `ir run` work end to end on the MVP subset, with
rustc-style diagnostics at every layer, a UI snapshot suite, and a
fuzz smoke harness that already caught and fixed a real bug.

## What was built this phase

### ir-interp (checked-memory tree-walking interpreter)

Per docs/MEMORY_MODEL.md §5.1:

- **Move poisoning**: owning values (arrays/records) moved out of a
  binding leave a `Moved` marker; any later use is IR0382 with the
  move site as a secondary label. Consumes at call boundaries (a
  consume-mode parameter poisons its argument) and via consume-mode
  method receivers.
- **Arithmetic checks**: int +,-,* panic on overflow (IR0601) via
  `checked_*`; `/`, `//`, `%` by zero panic (IR0602). `/` on two ints
  is integer division per SPEC §8.1; any float makes the result float.
- **Indexing**: 1-based. Out-of-range **write** panics (IR0603) with
  the attempted index, the valid range, and the creation site of the
  array as a labeled child snippet (tracked by allocation identity, so
  it works through variables). Out-of-range **read** yields nil —
  the `T?` discipline of SPEC §2.5 that SYNTAX.md P8 relies on.
  `xs[0]` (provably invalid) panics on both read and write.
  `xs[#xs + 1] = v` appends.
- **Recursion budget**: 512 nested calls → IR0605 with the depth
  note (the AST-walker needs real stack per frame; the Phase 4 MIR
  interpreter raises this to 200k).
- **Step budget**: 5M executed statements → IR0605-class "ran too
  long" diagnostic. A syntactically-valid program can never hang the
  interpreter (found necessary by fuzzing).
- Semantics: short-circuit `and`/`or` with `T?` unification (`x or
  "default"`), structural `==` (deep for arrays/records), `#` counts
  code points for strings / elements for arrays, `s[i]` is the i-th
  code point, string concat only string+string (tostring suggested),
  `ipairs`/`pairs` iterate arrays (elements) and records (field
  names), method calls `obj:m(...)` resolve through namespaces with
  implicit `self`, `local function` sugar binds named function
  values, `drop(x)` releases early, float loop guard, `continue` in
  loops.
- 17 unit tests incl. the golden example, the full class idiom,
  sieve (SYNTAX.md P12), overflow/div0/OOB/recursion panics,
  deep-copy semantics, nil fallback.

### ir-driver (the `ir` CLI)

- `ir run FILE.ir` — check then execute; exit 0 / 1 (compile errors)
  / 101 (runtime panic), rustc convention.
- `ir check FILE.ir` — check only; `--show-modes` prints every
  function's inferred read/mutate/consume parameter modes.
- `ir explain CODE` — long-form explanation for all 36 codes.
- `--emit=tokens|ast`, `--time` (per-stage timings), 
  `--error-format=json` (machine-readable, one object per line, with
  spans + suggestions + applicability), `--color=auto|always|never`
  (honors NO_COLOR + tty), `--deny-warnings`.
- Diagnostics print to **stderr** (program output on stdout), SIGPIPE
  safe; programs run on a 512 MB stack so deep-but-legal recursion
  works.

### tests/ui — rustc-style snapshot suite

- Harness: `crates/ir-driver/tests/ui_runner.rs`. Four suites:
  `compile-fail` (15), `run-pass` (8), `panics` (5), `memory` (4) —
  32 cases. `.stderr` snapshots of rendered diagnostics, `.out`
  snapshots of stdout + exit code. `IRR_UI_BLESS=1 cargo test`
  regenerates. Paths in snapshots are normalized (machine-
  independent).
- Memory corpus (one bug per file, phase-tagged): use-after-move,
  partially-moved record, double-drop, move-into-call. The
  IR0502-style iterator-invalidation check is a Phase 3 target
  (documented in MEMORY_MODEL.md §9).

### Fuzz smoke + the bug it found

`crates/ir-driver/tests/fuzz_smoke.rs` — zero-dependency
(libFuzzer-free) smoke: deterministic xorshift PRNG over (a) random
grammar soup (100 programs, front end only) and (b) byte-mutated
seed corpus (100 programs, executed under a 2k-step budget). Any
panic = failure.

**Found a real bug on first run**: the parser's error-recovery loop
hung forever on input as small as `end \n else` — `resync()`
treated block terminators (`end`/`else`/`elseif`/`until`) as sync
points, but at nesting level 0 nobody consumes them, so the
parse→error→resync cycle made no progress. Fixed: terminators are
not sync points (only `stops` may stop on them); regression test
added (`terminators_alone_terminate`); the hang also motivated the
interpreter step budget.

### Examples

`examples/` — 8 programs (hello/golden, class idiom, sieve, loops,
ownership, nil-safety, errors tour, panics tour), all verified via
`ir run`; CI runs them on every push.

### CI + packaging

`.github/workflows/build.yml` ported from EzScript: test (unit +
UI + fuzz + examples) → release build matrix (Windows MSVC + Linux
GNU) → Arch package placeholder job. `packaging/arch/README.md`
documents the Phase 7 packaging plan (PKGBUILD, .pkg.tar.zst
without makepkg, pacman repo on Pages, editor-extension sync).

## Numbers

- `cargo test --workspace`: **75 passed, 0 failed**
  (ir-span 5, ir-diag 6, ir-lexer 12, ir-parser 16, ir-hir 13,
  ir-interp 17, UI suites 4, fuzz smoke 2)
- Error codes documented: 36 (docs/ERRORS.md regenerated)
- Zero third-party dependencies still (workspace builds offline)

## Honest limitations (unchanged from Phase 1 unless noted)

- IR0502 iterator invalidation: static check still Phase 3 (the
  interpreter takes a snapshot at loop entry, which is sound but
  coarser than the planned static rejection).
- Closures as values (function expressions outside `local function`)
  still rejected with a clear message (Phase 4).
- Recursive functions keep Unknown types (no fixpoint through
  cycles) — they run; their bodies are type-checked loosely.
- Definite-initialization (IR0390) still lands with MIR (Phase 3).
- `--time` prints coarse stage timings (the fine-grained per-pass
  counters arrive with MIR instrumentation in Phase 4).
- The interpreter is a Phase-2 scaffold by design: behavior is
  specified to match the Phase 4 MIR interpreter exactly, and the UI
  corpus is the differential baseline for that swap.

## Next

Phase 3 per the plan: MIR (lowering, drop elaboration, NLL borrow
regions on MIR) and the static IR0502/IR0390/IR0384 checks on it;
then Phase 4 (MIR interpreter swap + differential testing against
this corpus).
