# EzScript code review and improvements

This document is the review of the original `Interpreter/ezscript.py`
(single 1,285-line file) that motivated the 0.3.0 restructure, plus the
list of confirmed bugs (each one reproduced on the original interpreter
before fixing) and the remaining design debt.

## What changed in 0.3.0

The single file was split into a small package with one responsibility
per module:

```
Interpreter/
├── ezscript.py            # thin CLI entry point (same command as before)
└── ezscript_lang/
    ├── errors.py          # EzScriptError, Return, Break, Continue
    ├── config.py          # comment styles and other configuration
    ├── textutils.py       # the ONE implementation of string-aware scanning
    ├── builtins.py        # console standard library (len, str, ...)
    ├── graphics.py        # window/drawing API (tkinter/PIL optional)
    ├── expressions.py     # expression evaluation
    └── interpreter.py     # statement execution, one handler per statement
```

`python Interpreter/ezscript.py file.ez` still works exactly as before
(the VS Code extension command is unchanged), and so does
`python -m ezscript_lang file.ez`.

A test suite (`tests/run_tests.py`, 71 tests) locks in every fix below.
Run it with:

```
python tests/run_tests.py
```

## Confirmed bugs (all reproduced on the old interpreter, all fixed)

| # | Bug | Old behavior (reproduced) | Now |
|---|-----|---------------------------|-----|
| 1 | Concatenating two string literals | `print("cat" + "dog")` → `cat" + "dog` — `eval_expr` treated any expression starting *and ending* with a quote as one literal and stripped only the outermost quotes | `catdog` |
| 2 | `**=` augmented assignment | `x **= 3` → `Variable 'x *' is not defined` — `*=` was matched before `**=` | `8` |
| 3 | Natural-language operators rewritten inside strings | `print(name + " is " + name)` → `Sam == Sam`; `"the flag is true"` in a compound expression became `"... is True"` | strings are never touched: `Sam is Sam` |
| 4 | Escape processing order | `"back\\n"` printed `back\` + a real newline (chained `replace` re-processed its own output) | literal `back\n` |
| 5 | Nested `loop` clobbers `loop_index` | after an inner `loop 3 times`, the outer loop's `{loop_index}` printed `2` (the inner value) | prints the outer loop's own index; each loop restores the previous value on exit |
| 6 | Multi-line list/dict continuation counted brackets inside strings | `let xs be ["a{b", 2]` swallowed the next line and crashed with `list index out of range` | brackets inside strings are ignored; `print(xs[0])` → `a{b` |
| 7 | Augmented-assignment detection on the raw line | `print("a+=b")` → `Variable 'print("a' is not defined` | prints `a+=b` |
| 8 | `let` without `be` was silently ignored | `let x = 5` did nothing at all | clear error: `let statement is missing 'be'` |
| 9 | A function that raised left the global variables polluted | after `try: risky(99) catch: ...`, a global named `a` could hold the function's parameter `99` | parameters are restored even on error (`try/finally`) |
| 10 | `print` interpolated values a second time | a value that itself contained `{name}` was re-interpolated | interpolation happens exactly once, when each string literal is evaluated |
| 11 | Blocks indented 1–3 spaces were silently skipped | an `if` body indented by 2 spaces parsed but never executed | any deeper indent runs (the block scanner and executor now agree) |
| 12 | Graphics functions silently no-oped without a window | `drawCircle(...)` before `createWindow` returned `None` invisibly | clear error: `No window has been created yet; call createWindow(width, height, title) first` |
| 13 | tkinter/PIL were hard import dependencies | the interpreter crashed at startup on systems without python3-tk, even for pure console programs | imports are optional; window functions raise a clear call-time error |
| 14 | `createWindow` had two contradictory defaults for `canMaximize` | `_create_window` said `True`, the API wrapper always passed `False` | one documented default (`False`) |
| 15 | CLI gave no feedback with wrong arguments | `python ezscript.py` exited 1 silently | prints `Usage: python ezscript.py <file.ez>` |
| 16 | Dead code | the `let ... be input(...)` branch was unreachable (the general `let` handled it first); the `.`-method-call branch was unreachable (the general call branch matched first); `return` was wrapped into an error before `run_file`'s `except Return` could ever see it | removed / fixed, so the code says what it does |

## Improvements beyond bug fixes

- **Interpolation works in every string literal, and supports
  expressions.** Before, `{name}` was only replaced when the whole
  expression was one bare literal: `"a" + "{x}"` did not interpolate.
  Now every literal interpolates, and a placeholder can be any
  expression — `print("best: {max(scores)}")` — falling back to literal
  text when it is not valid (undefined names stay visible, like
  before). Values containing quotes or braces can no longer break the
  surrounding expression (they are re-encoded, never spliced as text).
- **String-aware splitting everywhere.** `write "a to file b" to file
  "out.txt"` and `let s be "to be or not"` now split on the *real*
  `to file` / `be`, because keyword search skips string literals.
- **One implementation of each string rule.** Comment stripping, quote
  scanning, comma splitting, brace depth and escape handling live only
  in `textutils.py`; the old file had four drifting copies of the same
  hand-rolled scanner, which is exactly where bugs 1–7 came from.
- **A test suite.** 71 tests cover every statement, every bug above,
  and run `Examples/basics.ez` against its exact expected output, so
  regressions are caught before they ship.

## Remaining design debt (deliberately *not* fixed in the Python code)

These are structural — they need the native rewrite (see
`docs/ROADMAP.md`), not patching:

1. **Expressions are evaluated with Python's `eval()`.** Even with
   `__builtins__` emptied, this means EzScript's expression language is
   whatever Python accepts (its error messages, its semantics, its
   attack surface) instead of a language *you* define.
2. **No real scoping.** Functions fake it by snapshotting and restoring
   the global variable dict; there are no closures, and every call is
   a full global copy. (The Rust starter already does this properly
   with environment chains.)
3. **Unknown statements are silently ignored.** A line the interpreter
   does not recognize does nothing (fixed in the Rust starter, kept for
   compatibility in Python).
4. **No index assignment.** `items[0] = x` / `d["k"] = v` are
   impossible; only whole-variable `let` exists.
5. **Extra function arguments are silently dropped** (`zip` in the
   original `make_func`); too many arguments should be an error.
6. **No module system.** `.ez` files cannot import each other.
7. **Performance.** Line-based execution re-parses every statement on
   every loop iteration and rebuilds the builtins dict for every
   expression.

## The VS Code extension

`Extension/package.json` declares `"main": "./extension.js"` but the
repository never contained that file (nor
`language-configuration.json`, nor the icon files it references), so
the extension could not activate at all — F5 never worked from this
repository as shipped. 0.3.0 adds a working `extension.js` (runs the
current file through `Interpreter/ezscript.py`), the missing
`language-configuration.json`, and placeholder icons.
