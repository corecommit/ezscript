# EzScript code review — history of the 0.3.0 restructure

> **Note (1.0.0):** this document is the review of the *old Python*
> interpreter that motivated the native rewrite. The Python interpreter
> and its test suite were removed in 1.0.0 when the Rust `ez` binary
> reached (and passed) feature parity; git history keeps them. The
> findings below are why the native interpreter was designed the way it
> is — in particular why it has a real tokenizer instead of string
> surgery, and why every error is a typed diagnostic.

## What the review found

The original `Interpreter/ezscript.py` was a single 1,285-line file
whose four hand-rolled copies of string scanning had drifted apart.
Confirmed bugs (each reproduced on the original before fixing):

| # | Bug | Old behavior (reproduced) | After the fix |
|---|-----|---------------------------|-----|
| 1 | Concatenating two string literals | `print("cat" + "dog")` → `cat" + "dog` — any expression starting *and ending* with a quote was mistaken for one literal | `catdog` |
| 2 | `**=` augmented assignment | `x **= 3` → `Variable 'x *' is not defined` — `*=` matched first | `8` |
| 3 | Natural-language operators rewritten inside strings | `print(name + " is " + name)` → `Sam == Sam` | strings are never touched |
| 4 | Escape processing order | `"back\\n"` printed `back\` + a real newline (chained `replace` re-processed its own output) | literal `back\n` |
| 5 | Nested `loop` clobbered `loop_index` | after an inner `loop 3 times`, the outer loop's index printed `2` | each loop restores the previous value |
| 6 | Multi-line continuation counted brackets inside strings | `let xs be ["a{b", 2]` swallowed the next line and crashed | brackets inside strings are ignored |
| 7 | Augmented-assignment detection on the raw line | `print("a+=b")` → `Variable 'print("a' is not defined` | prints `a+=b` |
| 8 | `let` without `be` silently ignored | `let x = 5` did nothing | clear error with the correct form |
| 9 | Functions that raised left globals polluted | caught errors left the function's parameters behind | parameters restored even on error |
| 10 | `print` interpolated values a second time | values containing `{name}` were re-interpolated | interpolation happens exactly once |
| 11 | Blocks indented 1–3 spaces silently skipped | an `if` body indented by 2 spaces never ran | any deeper indent runs |
| 12 | Graphics functions silently no-oped | `drawCircle(...)` before `createWindow` returned `None` invisibly | clear error |
| 13 | tkinter/PIL were hard import dependencies | the interpreter crashed on startup on machines without them | console programs run anywhere |
| 14 | Dead code | unreachable branches (`let ... be input(...)`, the `.`-method branch) | removed |

## Structural findings that motivated the rewrite

1. **Expressions were evaluated with Python's `eval()`** — EzScript's
   expression language was whatever Python accepted, including its error
   messages and its attack surface, instead of a language *we* define.
2. **No real scoping** — functions faked it by snapshotting and
   restoring the global variable dict; no closures.
3. **Unknown statements were silently ignored** — a typo'd keyword did
   nothing, invisibly.
4. **No index assignment** — `items[0] = x` was impossible.
5. **No module system.**
6. **Performance** — line-based execution re-parsed every statement on
   every loop iteration.

Every one of these is answered in the native interpreter: a real
tokenizer (INDENT/DEDENT tokens, not string surgery), a recursive-descent
parser producing an AST, a tree-walking evaluator with environment
chains (functions and loops scope properly), rustc-style diagnostics
with codes and help, and errors on unknown statements instead of
silence.

The rewrite approach and the C vs C++ vs Rust comparison that led to
Rust are in [ROADMAP.md](ROADMAP.md); the full user-facing guide is in
[USAGE.md](USAGE.md).
