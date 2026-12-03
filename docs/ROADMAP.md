# EzScript native rewrite: choosing C, C++ or Rust, and how

This is the plan for turning EzScript into a standalone interpreted
language (no Python dependency, single binary, own parser and
evaluator). A working **starter implementation in Rust already lives in
[`native/ezscript-rs`](../native/ezscript-rs)** — it runs
`Examples/basics.ez`, `strings.ez`, `functions.ez` and `files.ez` with
byte-identical output to the Python interpreter, and has 34 tests.
Everything below is already demonstrated there.

## Which language: recommendation

**Write the interpreter in Rust.** Use C++ only if you already know it
well and know you will not maintain the project with anyone else; do
not use C for this. Concretely:

| Criterion | C | C++ | Rust |
|---|---|---|---|
| Representing an AST (`Value` = number *or* string *or* list *or* function) | Hand-rolled tagged unions + manual `free` everywhere | `std::variant` works but pattern matching is clunky (`std::visit`, no exhaustiveness) | `enum Value { ... }` + `match` — the compiler errors if you forget a case |
| Memory management | Manual, very easy to leak/double-free in an interpreter that passes values everywhere | RAII helps; shared AST nodes mean `shared_ptr`/raw pointer discipline | Ownership + `Rc<RefCell<...>>` for shared nodes; data races and leaks largely designed out |
| Error handling | Return codes / `setjmp` | Exceptions or `std::expected` | `Result<T, E>` — errors carry a line number and the type system forces you to handle them |
| Build + dependencies | Make/CMake by hand; no package manager | CMake + vcpkg/Conan | `cargo` — build, test, benchmarks, cross-compile, crates.io in one toolchain |
| FFI for a graphics/windowing library | Excellent | Excellent | Very good |
| First tool for a Python-background author | Unfriendly | Familiar OOP, unfamiliar footguns | Steeper first week, then the compiler teaches the rest |

The decisive arguments for an *interpreter* specifically:

1. **An interpreter is one giant `match` over a value/AST enum.** Rust's
   enums with data plus exhaustive `match` are exactly this shape; in
   C++ you reach for the visitor pattern or `std::variant`, and in C you
   hand-roll both the union and the memory management behind it.
2. **An interpreter hands the same value to many places** (function
   args, list elements, environments). Rust's ownership model is built
   for exactly this question ("who owns this value?"), which in C is the
   main source of bugs and in C++ is a constant review topic.
3. **One toolchain.** `cargo test` runs the golden-output suite;
   `cargo build --release` produces the binary the extension can call;
   `cargo bench` later measures the VM. No CMakeLists to maintain.

What you give up: a steeper first two weeks (borrow checker), and
compile times slower than C (irrelevant here).

## Architecture (what the starter already implements)

```
source text ──► lexer ──► tokens ──► parser ──► AST ──► tree-walking evaluator ──► output
               (with INDENT/          (one                (environments,
                DEDENT, string        function            control flow via
                escapes, comments,    per                 Result, builtins)
                merged "greater       statement)
                than"→">")
```

1. **Lexer** (`lexer.rs`): a real tokenizer. It emits `Newline`,
   `Indent` and `Dedent` tokens like Python's, so block structure is a
   *token* property, not string surgery on lines. Comment-only and
   blank lines vanish here. `x greater than 5` and `x > 5` produce the
   same tokens because the multi-word operators are merged in a
   post-pass.
2. **Parser** (`parser.rs`): recursive descent, one `parse_*` function
   per statement, precedence climbing for expressions (`or < and < not <
   comparison < add < mul < unary < power < call/index`). Grammar errors
   carry line numbers. `break` outside a loop and `print "x"` without
   parentheses are caught **at parse time**.
3. **AST** (`ast.rs`): `Value` (null, bool, number, string, list,
   builtin, function) and `Stmt`/`Expr` enums — this is the shape the
   whole language hangs off.
4. **Evaluator** (`interp.rs`): a tree-walker with an environment chain
   (globals → function call scopes → loop block scopes). `return`,
   `break`, `continue` travel through the error channel so they unwind
   correctly through nested calls. `loop_index` and `for each`
   variables are scoped to their loop, which fixes the clobbering bug at
   the design level rather than with save/restore.
5. **Builtins** (`builtins.rs`): registered by name in the global
   environment; adding one is one match arm.

This is deliberately a **tree-walker first**. It is simple, correct, and
fast enough for a teaching language. If performance ever matters, the
AST is a good front end for a bytecode VM later (phase 5) — you do not
throw any of this work away.

## What the starter covers (and what it intentionally does not)

Covered, with tests: `let` (including multi-assign/unpack and
`be read file`), all 7 augmented assignments, `print`, `if/elif/else`
(both `:` and `then`), `loop N times`, `while`, `for each`,
`function` (defaults, recursion with a depth guard, multi-value
`return`), `break`/`continue`, `throw`, `try/catch`, `wait`, `write`/
`append ... to file`, all the natural-language operators, string
interpolation of variables *and* expressions, lists + indexing
(including negative indices), short-circuit `and`/`or`/`not`, and a
builtin set (`len`, `str`, `int`, `float`, `abs`, `min`, `max`, `sum`,
`round`, `range`, `random`, `choice`, `input`).

Not yet, with the plan for each:

- **Dictionaries** — next value type + `{...}` literal in the parser.
  The Python interpreter already shows the intended semantics.
- **String/list methods** (`xs.append(1)`) — decide the story first:
  either real methods on the value type or builtin-style functions
  (`push(xs, 1)`). The starter's error on `{` placeholders keeps this
  explicit.
- **Tuples** — currently multi-value `return` yields a list (prints
  `[1, 2]` instead of `(1, 2)`). Fine to keep.
- **Windows/graphics** — no tkinter exists in a native binary. Pick a
  thin layer: `winit` + `softbuffer`/`tiny-skia` for pure Rust, or SDL2/
  raylib bindings. Wrap it behind the same `createWindow`/`drawCircle`
  builtin names so `.ez` programs do not change.
- **Chained comparisons** (`a < b < c`) — the Python version inherits
  them from Python's `eval`; the starter parses one comparison per
  expression. Either implement chaining or document it away.

## Suggested order of work

1. **Write the language spec down** (grammar, semantics, error cases —
   `docs/` + a `SPEC.md`). Right now "what is EzScript" is defined by
   what the Python implementation happens to accept; the biggest
   single improvement available is fixing that in writing.
2. **Port the Python test corpus** to the Rust side and grow it: every
   bug in `IMPROVEMENTS.md` becomes a test first, then the fix.
3. **Add dictionaries and methods**; reach output parity with the
   Python interpreter on all `Examples/*.ez`.
4. **Replace the extension's interpreter** with the native binary once
   it runs the examples your users actually write (keep the Python one
   as the reference implementation).
5. **Bytecode VM (only if needed)** — compile the AST to a small stack
   VM. Typical win over a tree-walker is 10–50×; a teaching language
   may never need it.
6. **Ecosystem polish**: `--version`, exit codes, a REPL, an LSP server
   for the VS Code extension, and `cargo fuzz` on the lexer/parser once
   untrusted `.ez` files are a thing.

## Testing strategy

- Golden-output tests: run `.ez` fixtures, compare stdout exactly (both
  interpreters already do this for `basics.ez`).
- Keep the Python interpreter as the reference until native parity,
  then freeze it (`docs/REFERENCE.md`).
- Fuzz the lexer/parser with arbitrary inputs once the extension
  ships — every crash found this way becomes a test case.
