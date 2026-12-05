# Phase 5 Report — Native Compiler (Cranelift)

Status: **core delivered, hardening incomplete**. `ir build` compiles
real programs to standalone native executables whose output,
diagnostics and exit codes match the interpreter (verified by hand on
a growing set; the automated differential suite is written but needs
harness fixes — details below). What is NOT done: benchmark numbers,
`--emit=asm`/`--sanitize`, Windows linking, and a green automated
native-diff run. This report states exactly what works and what does
not.

## What was built (this phase)

### 1. `ir-rt` — the native runtime (crates/ir-rt, ~1,600 lines)

- **Value model**: 16-byte tagged `Val` (`tag: u8, [u8;7], payload:
  u64`). Arrays/records are Rust `Box`es behind an `RcHeader`
  (refcount + allocation-site + len-at-creation); strings are
  NUL-less byte blocks. Reference semantics mirror the interpreter's
  `Rc` 1:1: `irrt_clone` = `Rc::clone`, `irrt_release` = `Rc::drop`,
  recursive child release at refcount 0.
- **Pointer ABI**: every runtime function takes/returns Vals through
  `*const Val`/`*mut Val` stack slots. This was a deliberate rework
  after the first design (Val as `I64X2` by value) hit
  calling-convention mismatches: rustc passes a 16-byte struct in two
  GPRs, Cranelift passes `I64X2` in an XMM register. Pointer passing
  removes the entire class of ABI hazards.
- **Checked operations**: the complete interpreter semantics —
  checked int arithmetic (IR0601 with `a op b` in the message),
  div/mod by zero (IR0602), 1-based indexing (read OOB → nil, `xs[0]`
  read → IR0603, write OOB → IR0603 with "created here" note and
  len-at-creation), string code-point indexing, moved-value poison
  checks (IR0382 with move-site label), unknown fields (IR0410),
  `..` string concat, structural equality, `tostring`/`tonumber`/
  `type_of`/`copy`, `print` (tab-joined, releases its args).
- **Diagnostics in the binary**: the compiler embeds the program
  source (`IRR_SRC`), a packed span table (`IRR_SITES` +
  `IRR_N_SITES`), and interned field-name keys (`IRR_KEYS` +
  `IRR_KEYS_PTRS` + `IRR_N_KEYS`). Runtime panics rebuild an
  `ir_diag::Diagnostic` and render it with the **same renderer** as
  `ir run` — a compiled binary's out-of-range report shows the
  source line and labels, e.g. IR0602 with the exact interpreter
  wording.
- **Leak registry** (debug profile): every allocation records its
  creation site; at exit, live allocations are reported as IR0620
  with the creation line labeled. `--release` disables tracking
  (MEMORY_MODEL §6).
- **Budgets**: 512-frame call depth (IR0605, message identical to
  the interpreter, including the "nested call depth" note).

### 2. `ir-codegen` — MIR → Cranelift (crates/ir-codegen/src/compile.rs)

- **Slot kinds** from `MirFn::local_tys` (added in Phase 5 to MIR):
  `int` → i64, `float` → f64, `bool` → i8 stack slots (unboxed),
  everything else → 16-byte `Val` slots. Unboxed int ops compile to
  inline Cranelift instructions calling `irrt_*_i64` only on the
  overflow path; floats are plain IEEE `fadd/fsub/fmul/fdiv`.
- **Function ABI**: uniform `fn(argc: i32, argv: *const Val, ret:
  *mut Val)`. Prologue: `irrt_check_depth(name, len, decl_site)` →
  (if params) `brif argc != nparams` → `irrt_check_arity` →
  `irrt_depth_enter`; zero all slots; unpack argv into param slots
  (refs transfer). Epilogue: release every boxed slot in reverse,
  `irrt_depth_exit`, return.
- **Move semantics**: `Operand::Move` of a boxed local reads the
  slot, then writes a `moved(site)` marker back (the interpreter's
  poisoning, at the same program points). `Copy` of a heap value
  retains; scalar copies are plain loads.
- **All MIR statements** are lowered: Assign/GetField/GetIndex/
  SetField/SetIndex/Bin/Un/Concat/Cmp/DeepCopy/Array/Record/Len/
  Drop/Call/Use, plus Goto/Branch/Return/Abort terminators. String
  literals become static data + `irrt_str_const`; records are built
  through packed 24-byte `RecPair` buffers; calls marshal arguments
  through 16-byte-per-item stack buffers.
- **Sites**: every span a checked op may mention is interned into
  the emitted `IRR_SITES` table; ops carry the site id as an i32
  immediate.

### 3. Driver — `ir build FILE.ir [--release] [-o/--out=NAME]`

Pipeline: front end (unchanged) → MIR (unchanged) → Cranelift
`ObjectModule` → `.o` → system `cc` link with the runtime staticlib
(embedded in the `ir` binary at build time via `build.rs`, so no
external files are needed) → standalone executable. Debug profile
default; `--release` sets `opt_level=speed` and disables leak
tracking. Linking uses `cc` (overridable with `IRR_CC`); Linux
ELF/x86-64 verified.

### 4. Front-end: flow-sensitive nil narrowing (gap closed)

`if x ~= nil then` (and the else-arm of `x == nil`) now narrows `T?`
to `T` inside the arm — previously documented in SPEC §2.5 and shown
in the language vision, but never implemented. This was found while
writing native smoke tests (`xs[i]` yields `int?`). Same behavior in
all three tiers (it is front-end typing, tier-independent).

### 5. Bug fixes from the Phase-4 baseline (all tiers benefit)

- **Branch conditions moved owning values**: `if t then` / `while r
  do` poisoned `t` in the MIR tier (the tree-walker borrowed). Fixed
  in lowering + regression test `condition-borrows.ir` (105 tests
  green at that commit).
- Interpreter-identical `print` argument release; branch-condition
  clone release; `#xs` borrows instead of retains.

## Verified by running (commands and results)

- `ir build hello.ir && ./hello` — functions, records, arrays,
  string concat, `tostring`, nil-checked indexing, `#xs`:
  output **byte-identical** to `ir run` (`7 / hello from compiled
  iridium / Ada has 100 / 44`), exit 0, **zero leaks** (IR0620 would
  fire otherwise).
- `ir build` on records/while/leak probes (m4–m9 in /tmp):
  all match the interpreter; the leak registry correctly reported a
  leaked record + string while the branch-condition clone bug
  existed, and reports zero after the fix.
- `./dbz2` (compiled `10 / 0`): renders IR0602 with source line and
  help text, exit 101 — same as the interpreter.
- Workspace: `cargo build` clean; `cargo test` 105 passing
  (pre-existing suites + new regression).

## Known limitations (nothing hidden)

1. **`tests/diff_native.rs` fails as a harness** although the same
   programs pass when built manually: the test's invocation of
   `ir build` returns failure in the cargo-test environment (exit
   -2 path) — needs debugging (likely cwd/env of the spawned
   process). Two real divergences it caught and are still open:
   `copy-is-a-word.ir` (native exits 101 — `copy()` lowering path)
   and `examples/class.ir` (method idiom through namespaces).
2. **No benchmarks yet**: the Phase-5 target table (compiled vs Rust
   -O vs interpreter) was NOT measured; `bench/` + `scripts/bench.sh`
   are not written. No performance claims are made.
3. `--emit=asm`, `--sanitize` (redzones/poisoning), release-profile
  bounds-check configurability: not implemented.
4. Windows: the `cc` link is Linux-only in practice; the MSVC/xwin
   story is documented in ARCHITECTURE §8 but not built.
5. Deep programs may exhaust the native stack before the 512-frame
   budget in debug builds (interpreter runs on a 512 MB stack
   thread); needs a stack-size guard or budget tuning for native.
6. The MIR tier's `recursion-too-deep` note text differs slightly
   from the tree-walker (pre-existing Phase-4 note); the native tier
   matches the MIR tier.

## Recommended next steps

1. Debug the `diff_native.rs` harness environment; fix the two real
   divergences (`copy()`, `class.ir` namespaces); get the 3-way
   differential suite green (it is the phase's core deliverable).
2. Write `bench/` (fib, loops, sieve, mandelbrot) + Rust equivalents
   + `scripts/bench.sh`; measure and report honest ratios.
3. `--emit=asm`, `--sanitize`, release bounds-check options.
4. Windows link story (clang/xwin) and CI matrix.
