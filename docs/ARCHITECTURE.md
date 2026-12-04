# Iridium Architecture

Version 0.1.0 — Phase 0 design document. Crate graph, MIR design,
backend comparison, testing strategy, and what is reused from EzScript.

---

## 1. Crate graph

```
                 ir-span ──► (leaf: files, spans, source map)
                    │
                 ir-diag ──► ir-span   (diagnostics: codes, labels, renderers)
                    │
                 ir-lexer ─► ir-span, ir-diag
                    │
                 ir-parser ► ir-span, ir-diag   (AST + lossless CST trivia)
                    │
                 ir-hir ───► ir-span, ir-diag, ir-parser?  no: ir-hir defines
                    │          its own AST input (parser exports AST types)
                    │
       ┌────────────┼──────────────┐
   ir-types     ir-mir ──► ir-hir  │
       │            │              │
       │        ir-borrowck        │
       │            │              │
       │        ir-interp (executes checked MIR; Phase 1: AST scaffold)
       │            │
       │        ir-codegen (Cranelift; Phase 5)
       │            │
       └──► ir-rt (runtime; Phase 5)
                    │
              ir-std (in Iridium itself, later)
                    │
              ir-driver (the `ir` CLI; ir-fmt, ir-lsp later)
```

Phase 1 realizes this as: `ir-span`, `ir-diag`, `ir-lexer`, `ir-parser`,
`ir-hir` (resolution + inference + modes + move check), `ir-interp`
(AST-walking scaffold that the MIR interpreter will replace), and
`ir-driver`. Later phases fill `ir-types` (out of ir-hir), `ir-mir`,
`ir-borrowck`, `ir-codegen`, `ir-rt`, `ir-std`, `ir-fmt`, `ir-lsp`.

Rules:
- `ir-span` depends on nothing. `ir-diag` depends only on `ir-span`.
- Diagnostics are values (`Diagnostic` structs) produced by every
  stage; only `ir-driver` renders them. No stage prints.
- The AST lives in `ir-parser` (with spans); `ir-hir` consumes it and
  produces resolved HIR + type/mode tables. `ir-mir` lowers HIR.
- Both backends consume **the same checked MIR** (Phase 3+): the
  interpreter executes MIR with shadow memory; Cranelift lowers MIR to
  machine code. Phase 1's AST interpreter is an explicitly temporary
  scaffold, behaviorally identical on the MVP subset, replaced in
  Phase 4.

## 2. MIR design (Phase 3, specified now)

Rust-mir-shaped, deliberately simpler:

- **Function = CFG** of extended basic blocks. Statements: `Assign(
  place, rval)`, `Drop(place)`, `Call`. Terminators: `Goto`,
  `If(cond, then, else)`, `Return`, `Panic(code, msg)`; Phase 6 adds
  `Call` as terminator for diverging calls.
- **Places**: `local`, `local.field(i)`, `local[idx]` — no derefs,
  no references in MIR: borrows exist only in borrowck's analysis of
  places, not as MIR types. This is the "second-class references"
  decision made concrete, and it is what makes lifetime syntax
  unnecessary.
- **Rvalues**: `Use`, `BinaryOp(op, a, b)`, `UnOp`, `Aggregate(
  record/array/enum)`, `Ref(kind, place)` (analysis-only, never
  materialized), `Cast`, `Len`.
- **Types in MIR**: monomorphic after Phase 2's monomorphization.
- **Drop elaboration**: a pass inserts `Drop` terminators per the
  SPEC §4 order and computes drop flags for conditionally moved
  locals.
- **Borrowck** runs on MIR: classic NLL region inference over the
  CFG, constraints generated from `Ref` rvalues and their use spans.
  Its errors map back to AST spans via the MIR→HIR→AST span chain.

## 3. Backend comparison (why Cranelift first)

| Criterion | Cranelift | LLVM (inkwell/llvm-sys) | C transpile (cc) |
|---|---|---|---|
| Build/dep weight | one Rust crate, no system LLVM | heavy; pinned LLVM version, build pain on Windows | needs a C compiler at build time |
| Compile latency | excellent (designed for JIT; was Firefox's Wasm tier) | poor (10-100x slower compiles) | medium |
| Codegen quality | good (~70-90% of LLVM -O2 typically on scalar/branchy code) | excellent | whatever cc -O2 gives |
| Windows story | pure Rust, MSVC-compatible object emission | llvm-prebuilt or choco, fragile | needs MSVC cl or mingw |
| Debuggability | simple, ours | C++ backend, huge | gdb on generated C, decent |
| Safety of integration | memory-safe FFI-free Rust API | unsafe C++ FFI everywhere | subprocess, safe but slow |
| License/maintenance | permissive, active (Bytecodealliance) | Apache-2.0, huge | n/a |

**Decision: Cranelift first** (matches the brief's FIRST_NATIVE_BACKEND
= Cranelift). Rationale: the project's promise is fast compiles +
very good (not peak) codegen, single-Rust toolchain on both Windows
and Linux, no unsafe FFI in the compiler. Where Cranelift's ceiling
shows (tight autovectorized loops), the benchmark suite will show the
gap honestly, and an optional LLVM backend (Phase 8 evaluation, behind
a feature flag, `ir build --backend=llvm`) can chase the last 10-20%
for compute-heavy code. C transpiling was rejected: no JIT/REPL story,
C toolchain dependency, worse diagnostics.

Interpreter performance strategy (Phase 4): direct MIR execution with
static unboxed layouts (i64/f64 in registers, tagged composites) —
target is CPython-class or better on the bench suite; numbers will be
published, wins or losses.

## 4. Diagnostics pipeline

`ir-diag` owns: code registry (`IRxxxx` / `IRWxxxx`), `Diagnostic`
(header, level, code, primary span+label, secondary spans+labels,
notes, helps, machine-applicable `Suggestion`s with applicability),
renderers (terminal with colors honoring `NO_COLOR`/tty; JSON for
LSP/`--error-format=json`), and the explain database (`ir explain
IR0502`, generated into `docs/ERRORS.md`). Every code registered has a
unit test (rendered output matches a snapshot) and an explanation
entry. Ported and extended from EzScript's `src/diagnostics.rs` (see
§7) — the renderer there is single-line-span only; Iridium's adds
multi-line spans, multiple labeled snippets, notes, suggestions.

## 5. Testing strategy (as the brief mandates)

- `tests/ui/**`: `.ir` files; compile-fail cases with `.stderr`
  snapshots; run-pass cases with `.out` (stdout) + exit code. The UI
  harness (a small Rust test-runner in `tests/`) runs each case
  through `ir check` / `ir run` and diffs rendered output.
- Differential backend pass (Phase 4, delivered):
  `tests/diff_backends.rs` runs every run-pass/panics UI case and
  every example on BOTH execution tiers (tree-walker and MIR
  interpreter, `--backend=mir`) and requires byte-identical stdout,
  stderr and exit codes; the fuzz smoke diffs the tiers on every
  clean random program too. Compiled mode (Phase 5) joins the same
  contract.
- Memory-bug corpus: `tests/ui/memory/` — one bug per file, each with
  the intended diagnostic code in its snapshot; the phase that makes
  each pass is recorded in the file's header comment.
- Snapshot update: `IRR_UI_BLESS=1 cargo test` regenerates `.stderr`.
- Fuzzing: `cargo fuzz` targets `fuzz_lex` and `fuzz_parse` (Phase 1
  adds the harness; CI runs a short fuzz job). ICEs print the
  "compiler bug" message with a repro hint (IR0900).
- Benchmarks: `bench/` with Rust equivalents; `scripts/bench.sh`
  prints interpreter vs compiled vs Rust ratios (Phase 4+).

## 6. CLI surface (Phase 1 subset in **bold**)

**`ir run f.ir`** (checked-memory tree-walker) · `ir run f.ir
--backend=mir` (MIR interpreter, Phase 4) · **`ir check f.ir`**
(+ `--show-modes`) · **`ir explain CODE`** · **`--error-format=json`**
· **`--emit=tokens|ast`** · **`--time`** · `ir build [--release]` ·
`ir repl` · `ir test` · `ir fmt` · `ir fix` · `ir new/init` · `ir
bench` · `ir doc` · `--emit=hir|mir|asm` · `--deny warnings`

## 7. Reused from EzScript (and how)

| EzScript piece | Disposition in Iridium |
|---|---|
| `src/diagnostics.rs` (520 lines): code constants, `render`, `print_all`, explain DB, `Palette`/`NO_COLOR` handling | **Ported & extended**: multi-line spans, secondary labels, notes/helps, suggestions, JSON renderer, `--deny warnings`. The rendering shape (header, `-->`, gutter, carets, `= help:`) carries over — it already matches rustc's look. |
| Parser recovery pattern (`parse_program_recovering` + `resync` at statement boundaries, error cap) | **Pattern ported** to the new recursive-descent+Pratt parser (statement-level sync points, error budget cap with summary line). |
| `.github/workflows/build.yml` (test → build matrix win/linux → package → pages → release) | **Adapted**: same job skeleton, renamed artifacts (`ir-windows-x86_64.exe`, `ir-linux-x86_64`), Arch package job drops the editor-extension deploy until editors land (Phase 7). |
| `packaging/arch/*` (PKGBUILD, build-package.py, install hooks) | **Adapted** in Phase 7 with the language renamed; skeleton copied now, wired to `ir` + docs. |
| `Extension/` (VS Code), `Zed/`, `tree-sitter-ezscript/` | **Phase 7**: grammars regenerated for Iridium syntax (they are indentation-based/English-keyword; nothing survives content-wise, only structure). |
| REPL scaffolding (`src/repl.rs`) | Phase 4: idea of incomplete-input detection (`is_incomplete`) carries over. |
| Interpreter, AST, lexer, methods, builtins (language semantics) | **Not reused** — EzScript is indentation-based with English keywords, dynamically typed, reference-semantics tables; nothing fits a Lua-syntax static language. |
| `--time` flag | Kept (brief requires). |

## 8. Repository layout (Phase 1 actual)

```
crates/
  ir-span/      src: lib.rs (FileId, Span, SourceMap, line/col)
  ir-diag/      src: lib.rs (codes.rs, diagnostic.rs, render.rs, json.rs, explain.rs)
  ir-lexer/     src: lib.rs (tokens, tokenizer with recovery)
  ir-parser/    src: lib.rs + ast.rs (AST with spans, Pratt expressions, recovery)
  ir-hir/       src: lib.rs + resolve.rs + types.rs + modes.rs + moveck.rs
  ir-interp/    src: lib.rs (AST-walking evaluator, panics as Diagnostics)
  ir-driver/    src: main.rs (CLI, --emit, --error-format, --time)
tests/ui/       .ir cases + snapshots
docs/           SPEC.md SYNTAX.md MEMORY_MODEL.md ARCHITECTURE.md ERRORS.md
                target-diagnostics/*.txt (30+)
fuzz/           fuzz targets (skeleton)
```

## 9. Divergences from the brief, flagged

1. Phase 1 ships an AST-walking interpreter instead of a MIR
   interpreter (MIR lands Phase 3; its interpreter Phase 4). The brief
   allows vertical slices; this keeps Phase 1 genuinely runnable
   end-to-end. Behavior on the MVP subset is specified to match the
   future MIR interpreter exactly (same panics, same output).
2. `ir-codegen` is absent until Phase 5 (per the phase plan).
3. Editor extensions and Arch packaging are skeleton-ported now,
   filled in Phase 7 (per the phase plan).
