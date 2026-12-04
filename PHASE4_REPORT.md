# Phase 4 Report — MIR Interpreter + Differential Testing

Status: **delivered**. The MIR tier now executes programs
(`ir run file.ir --backend=mir`), with semantics pinned to the
Phase 2 tree-walker by a differential test suite that runs the entire
corpus on both backends and requires byte-identical stdout, stderr and
exit codes.

## What was built

### MIR interpreter (`ir-mir/src/interp.rs`, ~1,100 lines)

Executes the lowered [`MirProgram`] directly:

- **Values**: the same model as the tree-walker — `Rc<RefCell<...>>`
  arrays/records, `Moved(Span)` poisoning — so aliasing and move
  semantics behave identically.
- **Checked-memory semantics, mirrored to the byte**: `show()`
  formatting (floats as `2.5`, tables as `table: [ ... ]`), 1-based
  indexing with **read OOB → nil, write OOB → IR0603, write at
  len+1 → append**, `xs[0]` read panics, `s[i]` returns the i-th
  code point, checked int arithmetic (IR0601), zero divisor
  (IR0602), `int/int = int` division, `^` producing floats,
  string concat only, structural equality, `tonumber/tostring/
  type_of/copy` builtins, IR0603 notes carrying the array's
  creation site and size.
- **Moves and drops**: `Operand::Move` of an owning value poisons the
  source slot; `Drop(place)` (explicit or scope-elaborated) releases
  it, and a later use reports IR0382 with the drop site labeled —
  the elaborated drops from Phase 3 are now executable facts.
- **Parameter modes** (MEMORY_MODEL §2): call-site lowering is
  mode-aware — `read`/`mutate` params receive the value by
  reference-semantics (Copy operand), only `consume` moves. Methods
  borrow `self`.
- **Budgets**: 5M statements and the tree-walker's 512-call depth
  with the identical IR0605 message and note, so both tiers abort at
  the same points. Execution runs on a dedicated large-stack scoped
  thread (debug-build frames are heavy; the depth budget still fires
  long before the native stack is at risk).

### Differential testing (the point of the phase)

- `crates/ir-driver/tests/diff_backends.rs`: every UI `run-pass` and
  `panics` case and every `examples/*.ir` runs on **both** backends;
  stdout, stderr and exit code must match byte-for-byte. Green.
- The fuzz smoke harness now runs both tiers on every clean random
  program and asserts identical stdout and panic codes
  (budget-exhaustion divergences are exempt — statement counting
  differs between tiers by design).
- `--backend=mir` is opt-in; the UI snapshot corpus stays pinned to
  the tree-walker, so no existing expectations changed except one
  (below).

### Bugs the differential harness caught (and fixed)

The MIR dump had never been executed before, so several latent bugs
surfaced the moment it was:

1. **`finish()` overwrote sealed blocks** — an explicit `return`
   sealed the current block, then `finish()` re-sealed the same id
   with an empty `return`, silently deleting every statement in it.
   Function bodies lowered to nothing; `--emit=mir` had been showing
   empty bodies since Phase 3 (its tests only asserted main-chunk
   content, so this slipped through).
2. **Loop-exit placeholder self-loops** — when a loop was the last
   statement of an `if` arm, its exit block kept the placeholder
   `goto bbN` pointing at itself (an infinite loop at run time; the
   sieve example hung until the 5M-step budget). Loop exits now seal
   through a fresh continuation block, and arm tails seal by the
   *current* block rather than the arm's entry block.
3. **Over-eager moves in borrowing positions** — `#xs`, `copy(x)`,
   comparisons, index/field reads, and arguments to read-mode
   functions lowered as `move`, poisoning values the program still
   used. Lowering now distinguishes moving from borrowing uses.
4. **Callee resolution** — plain top-level functions (hoist encodes
   the fid as `NsFunc("", "<fid>")`) and function-typed locals/globals
   didn't map to `Callee::Func(fid)`, so every such call was
   IR0304 at run time.
5. **IR0384 refinement** — whole-record *reads* (Copy into calls,
   assignments, drops) now also count as uses of a partially-moved
   record (previously only explicit `move` operands did).

### Pre-existing front-end bugs unmasked (both fixed in `ir-hir`)

- **`local function f` could not call itself**: the body was analyzed
  with a blank scope stack, so the recursive name was undeclared
  (IR0101). The body now sees its own binding in every analysis
  round.
- **`local function` FnInfos were re-pushed once per analysis round**,
  desynchronizing every function id (and duplicating MIR functions).
  Declarations are now idempotent by declaration-span key, with body
  re-analysis that repopulates the truncated local tables.
- **`recursion.ir` has been silently broken since Phase 2**: its UI
  snapshot had *recorded the compile error as expected output*
  (`// exit: 1` in `run-pass/`). With the fix it genuinely runs and
  prints `100`; the snapshot now says so. (The bless harness
  accepting an error snapshot inside `run-pass/` is worth tightening
  in a later phase.)

## Tests

- ir-mir: 26 unit tests (14 lowering/analysis from Phase 3 + 12
  interpreter semantics: arithmetic, strings/unicode, loops, arrays,
  append/len, OOB read/write rules, div-zero/overflow panics,
  recursion, class idiom, move/mode semantics).
- Differential: 3 tests covering 20+ programs, all byte-identical
  across backends.
- Workspace total: **104 passed, 0 failed** (was 89).

## Honest limitations

- The MIR interpreter is a validation tier and a codegen stepping
  stone, not a performance tier: it interprets the CFG but does not
  optimize. Cranelift codegen (Phase 5) is the next step and needs
  external-dependency approval per the phase plan.
- Statement-budget counting differs between tiers (a tree-walk step
  and an MIR statement are different units), so programs that hit the
  5M-steps budget may abort at slightly different points; the fuzz
  differential exempts exactly that case. Everything else must match.
- Native-stack depth: the interpreter still recurses in Rust for
  calls; the 512-call budget keeps it far from the 256MB thread
  stack, but a heap-allocated frame stack (raising the limit) comes
  with codegen.
- `enum` values, `fail`/`try`, and closures remain front-end-only
  surface (parse/analyze) — executing them is future work in both
  tiers, and they are absent from the runnable corpus, so the
  differential contract is unaffected.

## Files

- `crates/ir-mir/src/interp.rs` — new (interpreter + tests)
- `crates/ir-mir/src/lower.rs` — borrow-mode lowering, callee
  resolution, CFG fixes
- `crates/ir-mir/src/analysis.rs` — IR0384 read-use refinement
- `crates/ir-hir/src/analyze.rs` — local-function self-recognition +
  idempotent declarations
- `crates/ir-driver/` — `--backend`, `tests/diff_backends.rs`, fuzz
  differential, re-blessed `recursion` snapshot
