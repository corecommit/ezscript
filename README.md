# EzScript

EzScript is a beginner-friendly, English-like programming language
designed to be simple, readable, and powerful — plus a VS Code extension
with syntax highlighting, snippets and a Run button.

```ezscript
# Hello world
print("Hello, EzScript!")

# Variables
let name be "Player"
let score be 10

# Condition (both English-style and symbolic operators work)
if score greater than 5:
    print("Welcome {name}, your score is {score}")

# Loop
loop 3 times:
    print("EzScript is easy")
```

## Repository layout

```
Interpreter/        Python reference interpreter (ezscript_lang package)
Examples/           Example .ez programs
Extension/          VS Code extension (highlighting, snippets, Run button)
native/ezscript-rs  Native Rust interpreter starter (core subset)
tests/              Interpreter test suite (python tests/run_tests.py)
docs/               IMPROVEMENTS.md (code review), ROADMAP.md (native rewrite plan)
```

## Running EzScript programs

```bash
python Interpreter/ezscript.py Examples/basics.ez
# or
cd Interpreter && python -m ezscript_lang ../Examples/basics.ez
```

Window and drawing functions (`createWindow`, `drawCircle`,
`onKeyDown`, ...) need `python3-tk`; Pillow is needed for `loadImage`.
Everything else runs on any Python 3.10+ without dependencies — if the
GUI libraries are missing, console programs still work and window
functions raise a clear error.

## The VS Code extension (BETA VERSION)

This extension provides language support for **EzScript** within
Visual Studio Code:

- Syntax highlighting and code snippets
- Press **F5** to run your `.ez` file (output panel)
- "EzScript: Run in Terminal" for programs that read `input()`

### Installation

1. Open the Extensions view in Visual Studio Code.
2. Search for **EzScript**.
3. Install the extension.

To develop locally: open `Extension/` in VS Code and press F5
(*Extension Development Host*). The Run button executes the active
`.ez` file with `Interpreter/ezscript.py`; Python 3 must be on your
path (or set `ezscript.pythonPath`).

## Tests

```bash
python tests/run_tests.py          # interpreter test suite (71 tests)
cd native/ezscript-rs && cargo test  # native interpreter (34 tests)
```

## Going native (C / C++ / Rust)

The plan for a standalone interpreter, the language choice analysis and
a working Rust starter (lexer → parser → AST → tree-walking evaluator)
live in [docs/ROADMAP.md](docs/ROADMAP.md). The code review of the old
single-file interpreter — with every bug that was confirmed and fixed
in 0.3.0 — is in [docs/IMPROVEMENTS.md](docs/IMPROVEMENTS.md).
