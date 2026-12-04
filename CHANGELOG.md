# Changelog

## 0.1.0 — Phase 4: MIR interpreter + differential testing

### Added
- ir-mir/src/interp.rs: executes the lowered MIR with the exact
  checked-memory semantics of the tree-walker (same values, same
  panic texts, same OOB/append rules, same budgets)
- `ir run --backend=tree|mir` (default tree; UI snapshots pinned to
  the tree-walker)
- differential test suite (tests/diff_backends.rs): every UI
  run-pass/panics case and every example must produce byte-identical
  stdout/stderr/exit codes on both backends
- fuzz smoke now diffs both backends on every clean program

### Fixed
- MIR: finish() overwrote function bodies sealed by explicit returns
  (bodies lowered to nothing); loop-exit placeholder self-loops hung
  programs (sieve); borrowing uses (#xs, copy, comparisons, reads,
  read-mode args) wrongly moved; plain function calls failed to
  resolve (IR0304)
- HIR: `local function f` could not recurse (body saw a blank scope);
  local-function FnInfos were re-pushed per analysis round desyncing
  function ids; recursion.ir had silently failed since Phase 2 (its
  snapshot recorded the compile error as expected output) — now runs
- IR0384: whole-record reads count as uses of a partially-moved record


## 0.1.0 — Phase 3: MIR (lowering, drop elaboration, ownership analyses)

### Added
- ir-mir crate: place-based MIR (CFG basic blocks, single-def temps,
  Copy/Move operands), HIR→MIR lowering for all structured control
  flow, drop elaboration (scope exits, loop bodies, break/continue/
  return), `--emit=mir` dump
- IR0390 definite initialization: forward dataflow to fixpoint,
  intersection meet (static rejection in check/run)
- IR0384 partial moves: field move-out + whole-record use, with
  move-site and use-site labels; field write re-initializes
- IR0502 iterator invalidation: mutation of the iterated root inside
  the loop cycle, with loop-read-site and mutation-site labels
- fuzz smoke now lowers + analyzes MIR for every clean program
- 5 UI cases (37 total); 14 ir-mir unit tests; 89 workspace tests

### Fixed
- HIR globals table accumulated duplicate entries across analysis
  rounds (loop vars hoisted once per round) — truncated to the
  hoisted set before the final rounds
- MIR block ids and slot binding discipline rewritten (entry block
  pre-allocated, ids == indices, slots mirror HIR tables)


## 0.1.0 — Phase 2: checked-memory interpreter + `ir` CLI

### Added
- ir-interp: tree-walking checked-memory interpreter — move poisoning
  (IR0382 at run time), overflow (IR0601), divide-by-zero (IR0602),
  out-of-range write with creation-site note (IR0603), recursion
  budget (IR0605, 512), global step budget (5M), class idiom,
  ipairs snapshots, `local function`, structural equality
- ir-driver: `ir run|check|explain`, `--show-modes`, `--emit=tokens|ast`,
  `--time`, `--error-format=json`, `--color`, `--deny-warnings`;
  exit codes 0/1/101; diagnostics on stderr; SIGPIPE-safe
- tests/ui: rustc-style snapshot harness (IRR_UI_BLESS=1), 32 cases
  across compile-fail / run-pass / panics / memory
- fuzz smoke: 200 randomized cases; found + fixed a parser resync
  hang on stray block terminators (`end`/`else` at top level)
- examples/: 8 verified programs; CI runs them per push
- CI: test → win/linux release matrix → packaging placeholder,
  ported from EzScript's workflow
- 36 documented error codes (docs/ERRORS.md)

### Fixed
- parser: recovery no longer treats `end`/`else`/`elseif`/`until` as
  sync points (hang on `end \n else`)
- hir: locals truncated between analysis rounds (index drift); loop
  vars / `drop` / `local` declarations now recorded in resolutions;
  break/continue outside a loop is IR0008/IR0009; int `/` int is
  integer division; `{}` and positional tables are arrays; string
  indexing yields `string?`

## 0.1.0 — Phase 0 + Phase 1 (partial)

### Phase 0 (design, complete)
- docs/SPEC.md: full EBNF grammar, type system, ownership/move rules,
  drop order, integer semantics, panics, modules outline, stdlib outline
- docs/SYNTAX.md: answers to all 10 open syntax questions with
  alternatives + 12 full example programs
- docs/MEMORY_MODEL.md: per-mode guarantees, leak policy (`shared`
  cycles reported in checked modes), the cannot-express list
- docs/ARCHITECTURE.md: crate graph, MIR design, Cranelift decision
  with comparison table, EzScript reuse table
- docs/target-diagnostics/: 40 target diagnostic files

### Phase 1 (front end MVP)
- ir-span: FileId/Span/SourceMap, char-count columns, UTF-8 safe
- ir-diag: stable IRxxxx codes, Diagnostic values with primary +
  secondary labels, multi-line spans, notes/helps, machine-applicable
  suggestions, rustc-style terminal renderer (NO_COLOR aware), JSON
  renderer, explain DB (exhaustiveness unit-tested)
- ir-lexer: Lua 5.4 tokens + compound assignment, levelled long
  comments/strings, full error recovery, never panics
- ir-parser: recursive descent + Pratt, Lua precedence, statement
  recovery with error budget, methods (`A:b`), enum `type` decls,
  `is` expressions, `continue`, `drop`
- ir-hir: block-scope resolution with hoisting, record/array/optional
  inference, return-type inference, call-site→parameter propagation,
  inferred parameter modes (read/mutate/consume), use-after-move
  checking incl. consume-mode call arguments, `copy()` validation,
  did-you-mean suggestions (variables, fields, methods)

### Known limitations (documented in PHASE1_REPORT.md)
- IR0502 iterator invalidation: target only, check lands with MIR (P3)
- Closures parsed, rejected until Phase 2
- Recursive functions keep Unknown types (no fixpoint through cycles)
- Definite-initialization check lands with MIR (P3)
- ir-interp / ir-driver / UI harness / CI port: next session
