# Using EzScript — the `ez` interpreter

This is the complete guide to running EzScript programs with the
native `ez` interpreter: building it, running files, the interactive
REPL, understanding errors, and wiring up VS Code.

## Quick start

You need a Rust toolchain once (to build); after that `ez` is a single
self-contained binary with no runtime dependencies.

```bash
# build the interpreter (once, ~10 seconds)
cargo build --release

# run a program — that's all there is to it
./target/release/ez main.ez
```

The rest of this guide assumes you put the binary somewhere on your
PATH (see [Installing](#installing) below), so the examples just say
`ez main.ez`.

```bash
ez main.ez
```

Every example in `Examples/` runs the same way:

```bash
ez Examples/basics.ez
ez Examples/functions.ez
ez Examples/lists_dicts.ez
```

## Installing

Any of these work:

1. **From a GitHub Release** — the CI builds the binary for Windows
   and Linux on every `v*` tag (see
   [.github/workflows/build.yml](../.github/workflows/build.yml)).
   Download `ez-windows-x86_64.exe` (rename to `ez.exe`) or
   `ez-linux-x86_64`, put it on your PATH.
2. **From source** — `cargo build --release`, then copy
   `target/release/ez` (or `ez.exe`) anywhere on your PATH, for example
   `~/.local/bin` or `C:\Tools`.
3. **With cargo** — `cargo install --path .` installs `ez` into
   `~/.cargo/bin` (already on your PATH if you use Rust).

Check that it works:

```bash
ez --version
ez Examples/basics.ez
```

## The command line

```
ez <file.ez>            run an EzScript program
ez --time <file.ez>     run it, then print "Time took to execute: ..." to stderr
ez                      interactive REPL
ez --explain <CODE>     explain an error code (e.g. ez --explain EZ002)
ez --version | -V       print the version
ez --help | -h          full help, with all statements and built-ins
--color <auto|always|never>
```

Notes:

- Files must end in `.ez`.
- Relative file paths in your program (`read file "notes.txt"`) resolve
  from the directory you *run `ez` from, not from the script's folder.
- Exit code is `0` on success, `1` on an EzScript error, `2` on
  command-line mistakes, `101` if the interpreter itself crashes.

## The REPL

Running `ez` with no file starts an interactive session. Statements run
as you press Enter, and variables and functions persist between lines:

```
$ ez
EzScript 1.0.0 — type `help` for a quick reference, `exit` to quit
ez> let xs be [3, 1, 2]
ez> xs.sort()
[1, 2, 3]
ez> xs.append(9)
ez> xs
[1, 2, 3, 9]
ez> function double(x):
...     return x * 2
...
ez> double(21)
42
ez> exit
```

REPL rules:

- a lone expression prints its value (like Python's REPL)
- blocks (`if ...:`, `loop ...:`, `function ...:`) continue with a
  `...` prompt; an **empty line finishes the block**
- `exit` or `quit` (or Ctrl-D) leaves; `help` prints a quick reference
- errors are printed rustc-style, and the session keeps going

## The language in 60 seconds

```ezscript
# variables (no '=' anywhere — that's the point)
let name be "Ada"
let score be 10
score += 5

# printing with {placeholders} — any expression works
print("{name} scored {score} points, max is {max(score, 20)}")

# conditions: English or symbols, elif/else chains
if score greater than 20:
    print("high")
elif 10 less than score less than 20:
    print("medium")
else:
    print("low")

# loops
loop 3 times:
    print("iteration {loop_index}")

while score greater than 0:
    score -= 5

for each item in [1, 2, 3]:
    print(item)

# functions: parameters, defaults, multiple returns, recursion
function greet(who, greeting = "Hello"):
    return greeting + ", " + who

function minmax(a, b):
    if a less than b:
        return a, b
    return b, a

let lo, hi be minmax(9, 4)
print(greet("Ez"), lo, hi)

# data: lists, dictionaries, index assignment
let scores be [72, 88, 61]
scores.append(95)
let scores[0] be 70
scores[1] += 2

let ages be {"Ada": 36}
let ages["Alan"] be 41
print(ages["Ada"], ages.keys().sort().join(", "))

# errors
try:
    let average be sum(scores) / len(scores)
catch e:
    print("cannot compute: {e}")

throw "custom error"
```

### Statements

| Statement | Meaning |
|---|---|
| `let x be v` · `let a, b be v` | assign / unpack |
| `let items[0] be v` · `let d["k"] be v` | index assignment (lists must exist, dictionaries add the key) |
| `x += 1` (also `-=`, `*=`, `/=`, `//=`, `%=`, `**=`) | augmented assignment |
| `print(a, b)` | print, joined with spaces |
| `if c:` / `elif c:` / `else:` · or `... then` instead of `:` | conditions |
| `loop 5 times:` | repeat; `loop_index` is set inside |
| `while c:` | loop while true |
| `for each x in list:` | iterate |
| `function f(a, b = 1):` / `return v` / `return a, b` | functions |
| `break` / `continue` | loop control |
| `try:` / `catch e:` / `throw "msg"` | errors |
| `wait 2 seconds` | sleep |
| `write "text" to file "p"` · `append ... to file ...` · `let t be read file "p"` | files |

### Operators

Symbolic: `+ - * / // % **`, `== != < > <= >=`, `and or not`, `in`,
`not in`, unary `-`.

English: `is equal to`, `is not`, `is not equal to`, `greater than`,
`less than`, `greater or equal to`, `lesser or equal to`, `not equal
to`, `is` — and `x greater than 5 then` block style. Comparisons chain:
`1 less than x less than 10`.

### Built-ins

`len str int float type abs min max sum round range sorted random
choice input`

### Methods

| Type | Methods |
|---|---|
| strings | `upper`, `lower`, `trim`, `split(sep?)`, `contains`, `starts_with`, `ends_with`, `replace(a, b)` |
| lists | `append`, `pop`, `insert`, `remove`, `index`, `count`, `contains`, `reverse`, `sort`, `join(sep)` |
| dictionaries | `keys`, `values`, `contains`, `get(key, default?)`, `remove` |

Methods mutate in place (`xs.append(1)` changes `xs`) and mutating list
methods also return the list, so chains work:
`words.split().sort().join(", ")`.

Window/graphics functions (`createWindow`, `drawCircle`, `onKeyDown`,
...) are **not implemented yet** — they raise `EZ023` with a link to the
plan; see [ROADMAP.md](ROADMAP.md).

## Understanding errors

Errors look exactly like rustc's, with a stable code, the source line
underlined, and a `help:` hint on how to fix it:

```
error[EZ006]: expected 'be'
  --> main.ez:3:7
   |
 3 | let y 9
   |       ^
   |
   = help: a let statement is written `let y be value`
```

- several errors are reported in one run (the parser recovers between
  statements, like rustc)
- every code has a long explanation, rustc-style:

```bash
ez --explain EZ006      # why this happened and how to fix it
```

The full catalog of codes, causes and fixes is in
[ERRORS.md](ERRORS.md).

## VS Code

The extension runs the active `.ez` file with the **Run button** in the
editor title bar, the **Run ez** status bar item, or **F5** (output panel),
or "EzScript: Run in Terminal" (for programs that use `input()`). Each run
ends with `Time took to execute: ...`; set `ezscript.showExecutionTime` to
false to hide it.

In Zed, the "EzScript: Run file" task does the same; see `Zed/README.md`
for the one-line keybind.

It looks for the binary in this order:

1. the `ezscript.interpreterPath` setting
2. `target/release/ez` in this repository — build once with
   `cargo build --release`
3. `target/debug/ez`
4. an `ez` on PATH

If none is found, the output panel shows the exact build command to
run.

## Building and testing the interpreter itself

```bash
cargo build            # debug build
cargo build --release  # the fast binary
cargo test             # the 68-test suite (runs the Examples too)
```

The CI workflow does the same on every push, and builds release
binaries for Windows (.exe) and Linux on every `v*` tag.


## `ir fmt` — formatting (Phase 8)

`ir fmt FILE` pretty-prints an Iridium source file **in place**:
4-space indent, one statement per line, canonical spacing. It is
idempotent (`fmt(fmt(x)) == fmt(x)`).

```bash
ir fmt main.ir            # rewrite in place
IRR_FMT_CHECK=1 ir fmt main.ir   # exit 1 if it WOULD change (CI mode)
```

Notes:
- `local function f()` declarations keep their form — they are NOT
  rewritten to `local f = function(...)`: the declaration hoists the
  name for recursion, the assignment does not.
- Comments and blank lines are not preserved (the formatter works on
  the AST, which does not carry them).

## `ir repl` — interactive mode (Phase 8)

`ir repl` starts a line-oriented REPL. State persists across lines
(each entry re-checks and re-runs a growing program, so `local`
bindings from earlier lines stay in scope). Bare expressions echo
their value; `exit`, `quit` or Ctrl-D leave.

```
$ ir repl
Iridium REPL (v0.2) — Ctrl-D to exit
ir> local x = 21
ir> x * 2
42
ir> string.upper("hi")
HI
ir> exit
```

Runtime panics print their diagnostic but do not kill the session;
compile errors in a line leave the prelude untouched.

## Benchmarks (Phase 8)

`benchmarks/` holds four small programs (fib, sieve, strings,
map/filter) sized to the interpreter's step budget.
`scripts/bench.sh` runs each on **all three tiers** (tree, mir,
native via `ir build`), reports median wall time, and **fails if the
tiers disagree on output**:

```bash
cargo build --release -p ir-driver
./scripts/bench.sh            # add --quick for a single pass
```
