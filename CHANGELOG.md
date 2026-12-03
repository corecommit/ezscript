# Changelog

## [0.3.0] - 2026-12-03

### Changed
- Interpreter restructured: the single 1,285-line `ezscript.py` is now
  the `ezscript_lang` package (errors, config, textutils, builtins,
  graphics, expressions, interpreter) with a thin CLI entry — same
  commands as before (`python Interpreter/ezscript.py file.ez`,
  `python -m ezscript_lang file.ez`)
- Graphics (tkinter/PIL) are now optional imports: console programs run
  without them, window functions raise clear errors on machines without
  a GUI stack

### Fixed
- `print("cat" + "dog")` no longer prints `cat" + "dog` (expressions
  that merely start and end with quotes are no longer mistaken for one
  string literal)
- `x **= 3` no longer fails with `Variable 'x *' is not defined`
  (longest augmented operator now wins)
- Natural-language operators (`is`, `greater than`, `true`, ...) are no
  longer rewritten inside string literals in compound expressions
  (`print(name + " is " + name)` now prints `Sam is Sam`)
- Escape handling is done in one pass: `"back\\n"` now prints a literal
  backslash and `n`, not backslash + newline
- A nested `loop` no longer leaves its own `loop_index` behind for the
  outer loop (`loop_index` is restored when the loop ends)
- A `{` or `[` inside a string no longer makes the interpreter swallow
  following lines when scanning multi-line list/dict literals
- `print("a+=b")` is no longer parsed as an augmented assignment
- `let x be 5 # comment` and keywords like `be`/`to file` are now split
  outside strings (`write "a to file b" to file "out.txt"` works)
- A `let` without `be` is now an error instead of a silent no-op
- Functions now restore the global variables even when their body
  raises an error caught by EzScript `try/catch`
- Blocks indented by 1–3 spaces run instead of being silently skipped
- `createWindow` canMaximize default is consistently `False`
- `python ezscript.py` with no arguments prints a usage message
- Removed dead code: the unreachable `let ... be input(...)` branch, the
  unreachable `.`-method-call branch, duplicated escape/interpolation
  logic

### Added
- Interpolation now works in every string literal (including
  `"a" + "{x}"`) and placeholders can contain expressions:
  `print("best: {max(scores)}")`; invalid placeholders stay literal
- Test suite: `python tests/run_tests.py` (71 tests, includes
  `Examples/basics.ez` end-to-end)
- New examples: `strings.ez`, `functions.ez`, `lists_dicts.ez`,
  `files.ez`, `graphics.ez`
- `docs/IMPROVEMENTS.md` (full code review with reproduced bugs) and
  `docs/ROADMAP.md` (C vs C++ vs Rust analysis and the native rewrite
  plan)
- Native Rust interpreter starter in `native/ezscript-rs`: lexer with
  INDENT/DEDENT tokens, recursive-descent parser, AST, tree-walking
  evaluator with real scoping, 34 tests, byte-identical output to the
  Python interpreter on the core examples
- Working VS Code extension: `extension.js` and
  `language-configuration.json` were referenced by `package.json` but
  missing from the repository (the extension could not activate and F5
  did nothing); both are included now, along with placeholder icons

## [0.2.3] - 2025-12-30
- `print "hi"` changed to `print("Hi")`
- `broadcast` removed
- `set <variable> to <string>` removed
- Snippet Fixes

## [0.2.2] - 2025-12-30

### Added
- New window and graphics API features:
  - `createWindow`
  - `setWindowTitle`
  - `setWindowSize`
  - `setBackground`
  - `setWindowIcon`
  - `removeWindowIcon`
  - `showWindow`
  - `closeWindow`
  - `clearWindow`
  - `updateWindow`
  - `drawCircle`
  - `drawRectangle`
  - `drawLine`
  - `drawText`
  - `loadImage`
  - `onKeyDown`
  - `onKeyUp`
  - `keyStates`

## [0.1.2] - 2025-12-29
- Major Bug Fixes

## [0.1.1] - 2025-12-28
- Added Interpreter, use F5 to run the code or besides the run button press the drop down arrow and click run ez file
- Bug Fixes

## [0.0.3] - 2025-12-28
- Bug Fixes

## [0.0.2] - 2025-12-27
- Logo Change

## [0.0.1] - 2025-12-27
- Snippet Fixes

## [0.0.0] - 2025-12-27
- Initial release with only syntax highlighting
