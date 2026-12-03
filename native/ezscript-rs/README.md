# ezscript-rs — native EzScript interpreter (starter)

A std-only Rust implementation of the EzScript core: tokenizer with
real INDENT/DEDENT handling, recursive-descent parser, AST, and a
tree-walking evaluator with proper environments and line-numbered
errors. It is the starting point for the native rewrite described in
[`docs/ROADMAP.md`](../../docs/ROADMAP.md); the Python interpreter in
[`Interpreter/`](../../Interpreter/) remains the reference
implementation.

## Build and run

```
cargo build --release
cargo run --release -- ../../Examples/basics.ez
```

`basics.ez`, `strings.ez`, `functions.ez` and `files.ez` produce
byte-identical output to the Python interpreter.

## Tests

```
cargo test
```

34 tests, including end-to-end runs of the example files from the
repository. The interpreter runs on a dedicated thread with a 64 MB
stack: EzScript recursion consumes native stack, and the
`MAX_CALL_DEPTH` guard (not an OS stack overflow) should be the limit
that users hit.

## Supported subset

- `let` (single, multiple, unpacking, `be read file`), all augmented
  assignments (`+=` `-=`, `*=`, `/=`, `//=`, `%=`, `**=`)
- `print(...)`, `if/elif/else` (both `:` and `then`), `loop N times`
  (with `loop_index` scoped to the loop), `while`, `for each ... in`
- `function` with default parameters, recursion (with a depth guard),
  multiple `return` values (as a list)
- `break`/`continue` (parse-time checked), `throw`, `try/catch`,
  `wait N seconds`, `write`/`append ... to file`
- natural-language operators (`is equal to`, `greater or equal to`,
  `greater than`, `less than`, `not equal to`, `is not`, `is`),
  symbolic operators, short-circuit `and`/`or`/`not`
- string interpolation of variables *and* expressions
  (`"best: {max(scores)}"`)
- lists, indexing (negative indices included), builtins: `len`, `str`,
  `int`, `float`, `abs`, `min`, `max`, `sum`, `round`, `range`,
  `random`, `choice`, `input`

## Known differences from the Python interpreter

- Dictionaries are not implemented yet (the parser gives a clear
  error); see the roadmap.
- `loop_index` and `for each` variables are scoped to their loop; the
  Python interpreter (after 0.3.0) restores the previous value.
- Interpolation is strict: `"{undefined}"` is a *parse error* about the
  undefined name, not silently-left literal text. Typos surface
  immediately.
- Passing too many arguments to a function is an error (the Python
  version silently dropped extras).
- Unknown statements are parse errors (the Python version silently
  ignored them).

## Module map

| File | Responsibility |
|---|---|
| `src/lexer.rs` | tokens: words, strings, INDENT/DEDENT, merged NL operators |
| `src/ast.rs` | `Value`, `Stmt`, `Expr`, `EzErr` |
| `src/parser.rs` | recursive descent + precedence climbing, line-checked grammar |
| `src/interp.rs` | environments, control flow, statement/expr evaluation |
| `src/builtins.rs` | builtin function registry |
| `src/main.rs` | CLI (`ezscript-rs <file.ez>`), error display |
