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
Extension/       VS Code extension (Run button / F5 runs the ez binary)
Zed/             Zed extension (highlighting, brackets, indent, outline)
tree-sitter-ezscript/  the tree-sitter grammar both extensions build on
packaging/arch/  Arch package: PKGBUILD + editor-extension automation
docs/            USAGE, ERRORS, ROADMAP, IMPROVEMENTS
.github/         CI: tests + release binaries (Windows .exe, Linux)
```

## Build, test, release

```bash
cargo build --release   # build the ez binary
cargo test              # run the test suite
```

Pushing a `v*` tag builds release binaries for Windows and Linux
and attaches them to a GitHub Release (see
[.github/workflows/build.yml](.github/workflows/build.yml)).

## VS Code

Syntax highlighting, snippets, a **Run button** in the editor title bar
(also F5 and a status bar item) to run the active `.ez` file with the
`ez` binary (built once with `cargo build --release`, or set
`ezscript.interpreterPath`). "EzScript: Run in Terminal" is for
programs that use `input()`. Runs print "Time took to execute" (turn off
with `ezscript.showExecutionTime`). Details in [docs/USAGE.md](docs/USAGE.md).

## Zed

Same idea, native Zed extension in [Zed/](Zed/): syntax highlighting
(full grammar — indentation blocks, string interpolation, natural-language
operators), bracket matching and rainbow brackets, auto-indent with
`elif`/`else`/`catch` alignment, the outline panel, Vim text objects and
105 snippets. Install it from the Arch package (below) or as a dev
extension — see [Zed/README.md](Zed/README.md).

## Arch Linux package

`packaging/arch/` turns the whole repository into an `ezscript` package:

```bash
cd packaging/arch && makepkg -si          # or: build the .pkg.tar.zst elsewhere
sudo pacman -U ezscript-*-x86_64.pkg.tar.zst
```

### Updates through `pacman -Syu`

CI publishes a pacman repository to GitHub Pages on every push to `main`
(one-time setup: *Settings → Pages → Source: GitHub Actions*). Add it to
`/etc/pacman.conf` once:

```ini
[ezscript]
SigLevel = Optional TrustAll
Server = https://corecommit.github.io/ezscript/x86_64
```

then `sudo pacman -Sy ezscript` installs it, and from then on a normal
`sudo pacman -Syu` upgrades it. Each build is versioned
`<Cargo.toml version>-<workflow run number>`, so every push is newer than
the last. The packages are unsigned, hence `SigLevel = Optional TrustAll`.

The package installs `/usr/bin/ez`, the examples and docs — and on
install (`pacman -U`) it deploys the editor extensions automatically for
every user that already uses a supported editor: Zed (native or
Flatpak), VS Code, VS Code Insiders, VSCodium, Cursor and Windsurf.
Accounts created later (or newly installed editors) are covered on next
login via `/etc/profile.d`; opt out with `EZSCRIPT_SKIP_EDITOR_EXTENSIONS=1`.
`packaging/arch/build-package.py` builds the same `.pkg.tar.zst`
without makepkg (any distro with cargo + python-zstandard), and
`packaging/arch/test-package.sh` exercises the automation end to end.
Continuous integration builds the package on every push and attaches it
to the `v*` GitHub Releases next to the `ez` binaries
(`.github/workflows/build.yml`).

## Status and plans

Window/graphics functions (`createWindow`, `drawCircle`,
`onKeyDown`, ...) are not implemented in the native interpreter yet —
calling one raises `EZ023` with a pointer to the plan in
[docs/ROADMAP.md](docs/ROADMAP.md). The old Python interpreter (0.x)
was fully replaced in 1.0.0; see
[CHANGELOG.md](CHANGELOG.md) and
[docs/IMPROVEMENTS.md](docs/IMPROVEMENTS.md) for the history.
