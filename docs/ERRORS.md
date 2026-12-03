# EzScript error codes

Every error the `ez` interpreter raises has a stable code. The
interpreter prints it rustc-style with a `help:` hint and the source
line underlined; `ez --explain <CODE>` prints the long-form explanation
for any of them (the same text as below).

```bash
ez --explain EZ002
```

Codes are grouped by area:

- `EZ001`–`EZ012` — syntax (lexer + parser)
- `EZ013`–`EZ022` — runtime (values, calls, indexes)
- `EZ023`–`EZ029` — environment (graphics, files, waits)
- `EZ030` — language hints

---

## EZ001 — unexpected token after statement

A statement was followed by extra tokens that do not belong to it.

```ezscript
let x be 5 5        # error[EZ001]
```

**Fix:** remove the extra text, or split it onto its own line. Each
statement has one fixed shape — see [USAGE.md](USAGE.md).

## EZ002 — Variable is not defined

A name was used before anything defined it.

```ezscript
print(undefined_thing)   # error[EZ002]
```

**Fix:** define it first (`let undefined_thing be 42`) or check the
spelling — `score` and `scores` are different variables. Variables
inside a function are local to that function.

## EZ003 — type error

An operator or function got a value of the wrong type.

```ezscript
print("n = " + 5)        # error[EZ003]: cannot add string and number
```

**Fix:** convert first — `str(5)` makes it printable, `int("12")` /
`float("1.5")` make strings numeric.

## EZ004 — Cannot divide by zero

The right side of `/`, `//` or `%` was zero.

**Fix:** guard the divisor (`if count greater than 0:`), or catch the
error with `try` / `catch`.

## EZ005 — index out of range

An index was outside the list or string. A list of length 3 has valid
indexes `0..2` (and `-3..-1`).

**Fix:** check with `len(items)` before indexing.

## EZ006 — `let` missing `be`

```ezscript
let x 5              # error[EZ006]
let x be 5           # fix
```

EzScript deliberately has no `=` assignment.

## EZ007 — `print` requires parentheses

```ezscript
print "hi"           # error[EZ007]
print("hi")          # fix
```

## EZ008 — `break`/`continue` outside a loop

**Fix:** move it inside a `loop`, `while` or `for each` block. Inside a
function, use `return` to stop early.

## EZ009 — unterminated string literal

A string was never closed on the same line.

```ezscript
let s be "oops       # error[EZ009]
```

**Fix:** add the closing quote; escape quotes inside with `\"` or
`\'`. Multi-line strings are not supported — join with `\n`.

## EZ010 — unexpected character

Stray punctuation (`!`, `;`, ...), or a non-UTF-8 file. Negation is
spelled `not`, and there are no statement separators.

## EZ011 — invalid number

`12.` (dot with no digits after) and `.5` are not valid — write
`1.5` and `0.5`.

## EZ012 — unindent does not match any outer level

A line dedented to a level that is not one of the open blocks.

**Fix:** make indentation consistent (4 spaces per level is the
convention).

## EZ013 — expected an indented block

A block-opening statement (`if ...:`, `loop ...`, `function ...`) had
no indented body.

```ezscript
if x greater than 5:
print("big")         # error[EZ013]
```

**Fix:** indent the body one level deeper. In the REPL, keep typing
the indented lines and finish the block with an empty line.

## EZ014 — Missing required parameter

A function was called without one of its required parameters.

**Fix:** pass the value, or give the parameter a default in the
definition: `function greet(name, greeting = "Hello"):`.

## EZ015 — wrong argument count

Too many (or too few) arguments were passed. EzScript errors on extra
arguments on purpose, to catch copy-paste mistakes. Note method
argument rules use this code too (e.g. `append()` takes exactly 1).

## EZ016 — maximum call depth exceeded

Calls nested more than 2000 deep — almost always infinite recursion.

**Fix:** every recursive function needs a base case that returns
without recursing.

## EZ017 — try block must have a catch block

```ezscript
try:
    risky()
catch e:             # fix: every try needs a handler
    print(e)
```

## EZ018 — File not found

A `read file` path does not exist.

**Fix:** relative paths resolve from the directory you run `ez` from,
not from the script's folder. Check the name and the current directory.

## EZ019 — cannot write to file

`write`/`append` failed — the directory may not exist, or you lack
permission.

## EZ020 — dictionary key not found

```ezscript
let ages be {"Ada": 36}
print(ages["Alan"])          # error[EZ020]
```

**Fix:** check with `ages.contains("Alan")`, or use
`ages.get("Alan", 0)` for a fallback.

## EZ021 — not a function

Something that is not a function was called with `( )`.

**Fix:** check the spelling and that it is defined *before* the call.

## EZ022 — unknown builtin or method

```ezscript
xs.sortted()         # error[EZ022]: a list has no method 'sortted'
```

**Fix:** run `ez --help` for the full list of built-ins and methods.

## EZ023 — graphics not available yet

Window and drawing functions (`createWindow`, `drawCircle`,
`onKeyDown`, `keyStates`, ...) are part of the language's plan but not
implemented in the native interpreter yet.

**Fix:** remove or comment out the graphics calls for now; see
[ROADMAP.md](ROADMAP.md) for the plan.

## EZ024 — error thrown by the program

The program itself raised this with `throw`. Look at the `throw`
statement on the marked line, or catch the error with `try` / `catch`.

## EZ025 — invalid dictionary item

A dictionary item was missing its colon.

```ezscript
let d be {"Ada" 36}          # error[EZ025]
let d be {"Ada": 36}         # fix
```

## EZ026 — expected an expression

An expression was expected where there was none. In the REPL this can
just mean a multi-line expression (a list spread over lines) that
continues on the next line.

## EZ027 — expected ':' or 'then'

An `if`/`elif`/`while` header was not ended. Both styles are allowed:

```ezscript
if x greater than 5:
if x greater than 5 then
```

## EZ028 — wait needs a time unit

```ezscript
wait 2                # error[EZ028]
wait 2 seconds       # fix (fractions fine: wait 0.5 seconds)
```

## EZ029 — `else`/`elif` without a matching `if`

An `elif` or `else` must directly follow an `if` block at the same
indentation.

## EZ030 — assignment with `=`

```ezscript
x = 5                     # error[EZ030]
let x be 5                # fix
let items[0] be 9         # index assignment also uses `let`
let d["k"] be 1
```

Augmented assignment keeps its symbol: `x += 1`.
