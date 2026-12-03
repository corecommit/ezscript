# EzScript

EzScript is a beginner-friendly, English-like programming language with
**`ez`**, a fast native interpreter written in Rust (no runtime
dependencies — one small self-contained binary).

```ezscript
# Hello world
print("Hello, EzScript!")

# Variables — no '=' anywhere; that's the point
let name be "Player"
let score be 10
score += 5

# Conditions: English or symbols
if score greater than 12:
    print("Well played, {name}: {score} points")

# Loops
loop 3 times:
    print("attempt {loop_index}")

# Functions
function greet(who, greeting = "Hello"):
    return greeting + ", " + who

print(greet("EzScript"))

# Lists and dictionaries, with real methods
let scores be [72, 88, 61]
scores.append(95)
scores.sort()
let ages be {"Ada": 36}
let ages["Alan"] be 41
print(scores, ages.keys().sort().join(", "))
```

## Run a program

```bash
cargo build --release        # once
ez main.ez                   # or ./target/release/ez main.ez
```

`ez` with no file starts an interactive REPL; `ez --explain EZ002`
explains any error code, rustc-style. The full guide — installing,
REPL, the whole language on one page — is in
[docs/USAGE.md](docs/USAGE.md).

## Errors like rustc's

```
error[EZ006]: expected 'be'
  --> main.ez:3:7
   |
 3 | let y 9
   |       ^
   |
   = help: a let statement is written `let y be value`
```

Every error has a stable code, an underlined span and a fix hint;
several mistakes are reported in one run, and `ez --explain <CODE>`
prints the long-form explanation. The catalog is in
[docs/ERRORS.md](docs/ERRORS.md).

## Repository layout

```
src/             the interpreter: lexer, parser, ast, interp, methods,
                 builtins, diagnostics, repl
tests/           the test suite (68 tests, runs Examples/ end to end)
Examples/        example programs
Extension/       VS Code extension (F5 runs the ez binary)
docs/            USAGE, ERRORS, ROADMAP, IMPROVEMENTS
.github/         CI: tests + release binaries (Windows .exe, Linux, macOS)
```

## Build, test, release

```bash
cargo build --release   # build the ez binary
cargo test              # run the test suite
```

Pushing a `v*` tag builds release binaries for Windows, Linux and
macOS and attaches them to a GitHub Release (see
[.github/workflows/build.yml](.github/workflows/build.yml)).

## VS Code

Syntax highlighting, snippets, F5 to run the active `.ez` file with the
`ez` binary (built once with `cargo build --release`, or set
`ezscript.interpreterPath`). "EzScript: Run in Terminal" is for
programs that use `input()`. Details in [docs/USAGE.md](docs/USAGE.md).

## Status and plans

Window/graphics functions (`createWindow`, `drawCircle`,
`onKeyDown`, ...) are not implemented in the native interpreter yet —
calling one raises `EZ023` with a pointer to the plan in
[docs/ROADMAP.md](docs/ROADMAP.md). The old Python interpreter (0.x)
was fully replaced in 1.0.0; see
[CHANGELOG.md](CHANGELOG.md) and
[docs/IMPROVEMENTS.md](docs/IMPROVEMENTS.md) for the history.
