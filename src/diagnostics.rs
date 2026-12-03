//! Rustc-style diagnostics.
//!
//! Every EzScript error has a stable code (`EZ002`), a one-line message,
//! optional help on how to fix it, and a location (line, and when known
//! a column plus the number of characters to underline).
//!
//! Rendered, an error looks exactly like rustc's output:
//!
//! ```text
//! error[EZ002]: Variable 'undefined_thing' is not defined
//!   --> main.ez:2:9
//!    |
//!  2 | let y be undefined_thing + 1
//!    |         ^^^^^^^^^^^^^^^
//!    |
//!    = help: define it first with `let undefined_thing be ...`, or check the spelling
//! ```
//!
//! `ez --explain EZ002` prints the long-form explanation of any code,
//! like `rustc --explain E0308`.

use std::io::Write;

/// Error codes, grouped by area:
///   EZ001–EZ012  syntax (lexer + parser)
///   EZ013–EZ022  runtime (values, calls, indexes)
///   EZ023–EZ029  environment (files, graphics, waits)
///   EZ030+       language hints
pub mod code {
    pub const UNEXPECTED_TOKEN: &str = "EZ001";
    pub const UNDEFINED_VARIABLE: &str = "EZ002";
    pub const TYPE: &str = "EZ003";
    pub const DIVIDE_BY_ZERO: &str = "EZ004";
    pub const INDEX_OUT_OF_RANGE: &str = "EZ005";
    pub const LET_MISSING_BE: &str = "EZ006";
    pub const PRINT_PARENS: &str = "EZ007";
    pub const BREAK_OUTSIDE_LOOP: &str = "EZ008";
    pub const UNTERMINATED_STRING: &str = "EZ009";
    pub const UNEXPECTED_CHARACTER: &str = "EZ010";
    pub const INVALID_NUMBER: &str = "EZ011";
    pub const UNINDENT_MISMATCH: &str = "EZ012";
    pub const EXPECTED_INDENTED_BLOCK: &str = "EZ013";
    pub const MISSING_PARAMETER: &str = "EZ014";
    pub const WRONG_ARG_COUNT: &str = "EZ015";
    pub const RECURSION_TOO_DEEP: &str = "EZ016";
    pub const TRY_WITHOUT_CATCH: &str = "EZ017";
    pub const FILE_NOT_FOUND: &str = "EZ018";
    pub const CANNOT_WRITE_FILE: &str = "EZ019";
    pub const KEY_NOT_FOUND: &str = "EZ020";
    pub const NOT_A_FUNCTION: &str = "EZ021";
    pub const UNKNOWN_NAME: &str = "EZ022";
    pub const GRAPHICS_UNAVAILABLE: &str = "EZ023";
    /// An error thrown by the program itself with `throw`.
    pub const THROWN: &str = "EZ024";
    pub const BAD_DICT_ITEM: &str = "EZ025";
    pub const EXPECTED_EXPRESSION: &str = "EZ026";
    pub const EXPECTED_BLOCK_END: &str = "EZ027";
    pub const WAIT_UNIT: &str = "EZ028";
    pub const ELSE_WITHOUT_IF: &str = "EZ029";
    pub const USE_LET_TO_ASSIGN: &str = "EZ030";
}

/// An EzScript error, with everything needed to print it rustc-style.
#[derive(Debug, Clone)]
pub struct EzErr {
    pub code: &'static str,
    pub message: String,
    pub help: Option<String>,
    pub line: usize,
    /// 1-based column of the underline, when known.
    pub col: Option<usize>,
    /// How many characters to underline starting at `col`.
    pub span_len: usize,
}

impl EzErr {
    pub fn new(code: &'static str, line: usize, message: impl Into<String>) -> Self {
        EzErr {
            code,
            message: message.into(),
            help: None,
            line,
            col: None,
            span_len: 1,
        }
    }

    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// Replace the error code (used when a generic message is
    /// specialized at the call site, e.g. "expected 'be'" -> EZ006).
    pub fn map_code(mut self, code: &'static str) -> Self {
        self.code = code;
        self
    }

    /// Set the underline span (1-based `col`, `span_len` characters).
    pub fn at(mut self, col: usize, span_len: usize) -> Self {
        self.col = Some(col);
        self.span_len = span_len.max(1);
        self
    }

    /// Whether the REPL should keep reading instead of reporting:
    /// an indented block is expected, or the line just stopped
    /// mid-expression.
    pub fn is_incomplete(&self) -> bool {
        self.code == code::EXPECTED_INDENTED_BLOCK
            || self.message.contains("end of line")
            || self.message.contains("end of file")
    }
}

// --- small colored-text helpers -------------------------------------------

pub struct Palette {
    pub enabled: bool,
}

impl Palette {
    pub fn plain() -> Self {
        Palette { enabled: false }
    }

    pub fn red(&self, s: &str) -> String {
        if self.enabled {
            format!("\x1b[1;31m{}\x1b[0m", s)
        } else {
            s.to_string()
        }
    }

    pub fn green(&self, s: &str) -> String {
        if self.enabled {
            format!("\x1b[1;32m{}\x1b[0m", s)
        } else {
            s.to_string()
        }
    }

    pub fn blue(&self, s: &str) -> String {
        if self.enabled {
            format!("\x1b[1;34m{}\x1b[0m", s)
        } else {
            s.to_string()
        }
    }

    pub fn cyan(&self, s: &str) -> String {
        if self.enabled {
            format!("\x1b[36m{}\x1b[0m", s)
        } else {
            s.to_string()
        }
    }
}

// --- rendering ------------------------------------------------------------

/// Render one diagnostic rustc-style: header, `-->` location, the source
/// line with an underline, and the help hint.
pub fn render(err: &EzErr, source: &str, filename: &str, colors: &Palette) -> String {
    let mut out = String::new();
    out.push_str(&colors.red(&format!("error[{}]:", err.code)));
    out.push(' ');
    out.push_str(&err.message);
    out.push('\n');

    let lines: Vec<&str> = source.lines().collect();
    if err.line == 0 || err.line > lines.len() {
        return out;
    }

    let line_text = lines[err.line - 1];
    let col = err.col.unwrap_or(0);
    if col > 0 {
        out.push_str(&format!(
            "  {} {}:{}:{}\n",
            colors.blue("-->"),
            filename,
            err.line,
            col
        ));
    } else {
        out.push_str(&format!(
            "  {} {}:{}\n",
            colors.blue("-->"),
            filename,
            err.line
        ));
    }

    // Gutter, sized to the line-number width (rustc does the same).
    let width = err.line.to_string().len().max(2);
    out.push_str(&format!(
        "{:>w$} {}\n",
        "",
        colors.blue("|"),
        w = width + 1
    ));
    out.push_str(&format!(
        "{} {} {}\n",
        colors.green(&format!("{:>w$}", err.line.to_string(), w = width)),
        colors.blue("|"),
        line_text
    ));

    // Underline: either the given span, or the trimmed line.
    let caret = if col > 0 {
        let lead: String = line_text
            .chars()
            .take(col - 1)
            .map(|c| if c == '\t' { '\t' } else { ' ' })
            .collect();
        format!("{}{}", lead, "^".repeat(err.span_len))
    } else {
        let trimmed_len = line_text.trim_start().len();
        let lead = line_text.len() - trimmed_len;
        format!("{}{}", " ".repeat(lead), "^".repeat(trimmed_len.max(1)))
    };
    out.push_str(&format!(
        "{:>w$} {} {}\n",
        "",
        colors.blue("|"),
        caret,
        w = width
    ));

    if let Some(help) = &err.help {
        out.push_str(&format!("{:>w$} {}\n", "", colors.blue("|"), w = width));
        out.push_str(&format!("   {} {}\n", colors.cyan("= help:"), help));
    }
    out
}

/// Print several diagnostics and the rustc-style summary line.
pub fn print_all(
    errors: &[EzErr],
    source: &str,
    filename: &str,
    out: &mut dyn Write,
    colors: &Palette,
) {
    for err in errors {
        let _ = write!(out, "{}", render(err, source, filename, colors));
    }
    if !errors.is_empty() {
        let _ = writeln!(
            out,
            "{}",
            colors.red(&format!(
                "error: could not run {} due to {} previous error{}",
                filename,
                errors.len(),
                if errors.len() == 1 { "" } else { "s" }
            ))
        );
    }
}

// --- long-form explanations (ez --explain) --------------------------------

/// Long-form explanation for one error code, like `rustc --explain`.
pub fn explain(code: &str) -> Option<&'static str> {
    EXPLANATIONS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, text)| *text)
}

/// All known codes, in order.
pub fn all_codes() -> Vec<&'static str> {
    EXPLANATIONS.iter().map(|(c, _)| *c).collect()
}

const EXPLANATIONS: &[(&str, &str)] = &[
    (
        code::UNEXPECTED_TOKEN,
        "A statement was followed by extra tokens that do not belong to it.\n\n\
         Every EzScript statement has a fixed shape, e.g.:\n\n    \
         let name be value\n    \
         print(value)\n    \
         x += 1\n\n\
         Remove the extra text after the statement, or split it onto its\n\
         own line. To assign a value, remember EzScript uses `let`:\n\n    \
         let x be 5",
    ),
    (
        code::UNDEFINED_VARIABLE,
        "A name was used before anything defined it.\n\n\
         Define it first:\n\n    \
         let undefined_thing be 42\n\n\
         Also check the spelling — `score` and `scores` are different\n\
         variables — and remember that variables inside a function are\n\
         local to that function.",
    ),
    (
        code::TYPE,
        "An operator or function was applied to a value of the wrong type.\n\n\
         Common case:\n\n    \
         print(\"n = \" + 5)          # string + number does not work\n    \
         print(\"n = \" + str(5))     # convert first with str()\n\n\
         Use str(), int() or float() to convert between types before\n\
         combining values.",
    ),
    (
        code::DIVIDE_BY_ZERO,
        "The right side of `/`, `//` or `%` was zero.\n\n\
         Check the divisor before dividing:\n\n    \
         if count greater than 0:\n        \
         let average be total / count\n\n\
         This error can be caught with `try` / `catch`.",
    ),
    (
        code::INDEX_OUT_OF_RANGE,
        "An index was outside the list or string.\n\n\
         A list of length 3 has valid indexes 0, 1, 2 (and -3, -2, -1).\n\
         Check the length first with len():\n\n    \
         if i less than len(items):\n        \
         print(items[i])",
    ),
    (
        code::LET_MISSING_BE,
        "A `let` statement was missing its `be`.\n\n\
         The correct shape is:\n\n    \
         let name be value\n\n\
         EzScript deliberately has no `=` assignment; `x = 5` is an error\n\
         and `let x be 5` is the fix.",
    ),
    (
        code::PRINT_PARENS,
        "`print` was used without parentheses.\n\n\
         EzScript requires the call form:\n\n    \
         print(\"hello\")\n\n\
         not:\n\n    \
         print \"hello\"",
    ),
    (
        code::BREAK_OUTSIDE_LOOP,
        "`break` or `continue` appeared outside a loop.\n\n\
         Move it inside a `loop`, `while` or `for each` block. Inside a\n\
         function, use `return` instead of `break` to stop early.",
    ),
    (
        code::UNTERMINATED_STRING,
        "A string literal was never closed on the same line.\n\n\
         Add the matching quote. To put a quote inside a string, escape\n\
         it:\n\n    \
         print(\"she said \\\"hi\\\"\")\n\n\
         Multi-line strings are not supported; join with `\\n` instead.",
    ),
    (
        code::UNEXPECTED_CHARACTER,
        "The source contains a character EzScript does not use.\n\n\
         Check for stray punctuation (like `!` or `;`), or set your\n\
         editor to UTF-8. Negation is spelled `not`, and there are no\n\
         statement separators.",
    ),
    (
        code::INVALID_NUMBER,
        "A number literal was malformed.\n\n\
         Numbers look like `12`, `3.14` or `0.5`. `12.` (dot with no\n\
         digits after) and `.5` are not valid — write `0.5`.",
    ),
    (
        code::UNINDENT_MISMATCH,
        "A line was dedented to a level that does not match any open\n\
         block.\n\n\
         EzScript blocks close at exactly one of the indentation levels\n\
         currently open. Re-check the indentation of every line of the\n\
         block (use consistent spaces, e.g. 4 per level).",
    ),
    (
        code::EXPECTED_INDENTED_BLOCK,
        "A block-opening statement (`if ...:`, `loop ...`, `function ...`)\n\
         had no indented body below it.\n\n\
         Indent the body by one more level:\n\n    \
         if x greater than 5:\n        \
         print(\"big\")\n\n\
         In the REPL, keep typing the indented lines and finish the\n\
         block with an empty line.",
    ),
    (
        code::MISSING_PARAMETER,
        "A function was called without one of its required parameters.\n\n\
         Either pass a value for it, or give the parameter a default in\n\
         the definition:\n\n    \
         function greet(name, greeting = \"Hello\"):\n        \
         return greeting + \", \" + name",
    ),
    (
        code::WRONG_ARG_COUNT,
        "A function was called with more arguments than it takes.\n\n\
         Check the definition and remove the extra arguments. Unlike\n\
         some languages, EzScript errors when extra arguments are\n\
         passed, to catch copy-paste mistakes early.",
    ),
    (
        code::RECURSION_TOO_DEEP,
        "Function calls nested more than 2000 deep.\n\n\
         This usually means a function calls itself forever. Every\n\
         recursive function needs a base case that returns without\n\
         recursing:\n\n    \
         function count(n):\n        \
         if n less than 1:\n            \
         return 0\n        \
         return 1 + count(n - 1)",
    ),
    (
        code::TRY_WITHOUT_CATCH,
        "A `try:` block was not followed by a `catch` block.\n\n\
         Every try needs a handler:\n\n    \
         try:\n        \
         risky()\n    \
         catch e:\n        \
         print(e)\n\n\
         A `catch` without a variable (`catch:`) also works.",
    ),
    (
        code::FILE_NOT_FOUND,
        "A file that was read does not exist.\n\n\
         Relative paths are resolved from the directory you run `ez`\n\
         from, not from the script. Check the name with:\n\n    \
         let text be read file \"data.txt\"\n\n\
         and run `ez main.ez` from the folder containing data.txt.",
    ),
    (
        code::CANNOT_WRITE_FILE,
        "A file could not be written.\n\n\
         Check that the directory exists and you have permission to\n\
         write there. Use a path like \"out/notes.txt\" only when the\n\
         folder `out` already exists.",
    ),
    (
        code::KEY_NOT_FOUND,
        "A dictionary lookup used a key that is not in the dictionary.\n\n\
         Check keys with contains:\n\n    \
         if ages.contains(\"Ada\"):\n        \
         print(ages[\"Ada\"])\n\n\
         or use get with a fallback:\n\n    \
         print(ages.get(\"Ada\", 0))",
    ),
    (
        code::NOT_A_FUNCTION,
        "Something that is not a function was called.\n\n\
         Only functions and built-ins can be called with `( )`. If the\n\
         name is right, check that it is defined *before* the call, and\n\
         that you did not shadow it with a `let` of a different type.",
    ),
    (
        code::UNKNOWN_NAME,
        "An unknown built-in or method was used.\n\n\
         Run `ez --help` to list the built-ins, or see docs/USAGE.md for\n\
         the full list with examples.",
    ),
    (
        code::GRAPHICS_UNAVAILABLE,
        "A window or drawing function was used, but graphics are not\n\
         implemented in the native interpreter yet.\n\n\
         This API (createWindow, drawCircle, onKeyDown, ...) is planned;\n\
         see docs/ROADMAP.md for the status. Until it ships, remove or\n\
         comment out the window calls.",
    ),
    (
        code::THROWN,
        "The program itself raised this error with `throw`.\n\n\
         Look at the `throw` statement on the marked line, or catch the\n\
         error where it makes sense:\n\n    \
         try:\n        \
         risky()\n    \
         catch e:\n        \
         print(e)",
    ),
    (
        code::BAD_DICT_ITEM,
        "A dictionary literal item was missing its colon.\n\n\
         Each item is `key: value`:\n\n    \
         let ages be {\"Ada\": 36, \"Alan\": 41}",
    ),
    (
        code::EXPECTED_EXPRESSION,
        "An expression was expected where there was none.\n\n\
         This can be a typo, an empty placeholder, or — in the REPL —\n\
         simply a multi-line expression (a list spread over several\n\
         lines) that continues on the next line.",
    ),
    (
        code::EXPECTED_BLOCK_END,
        "An `if`, `elif` or `while` header was not ended with `:` or\n\
         `then`.\n\n\
         Both styles are allowed:\n\n    \
         if x greater than 5:\n    \
         if x greater than 5 then",
    ),
    (
        code::WAIT_UNIT,
        "A `wait` statement was missing its time unit.\n\n\
         Write:\n\n    \
         wait 2 seconds\n\n\
         Fractional values are fine: `wait 0.5 seconds`.",
    ),
    (
        code::ELSE_WITHOUT_IF,
        "`else` or `elif` appeared without a matching `if`.\n\n\
         An `elif` or `else` must directly follow the block of the `if`\n\
         (or an earlier `elif`) at the same indentation.",
    ),
    (
        code::USE_LET_TO_ASSIGN,
        "Assignment used `=` instead of `let ... be`.\n\n\
         EzScript spells assignment:\n\n    \
         let x be 5\n    \
         let items[0] be 9\n\n\
         Augmented assignment keeps its symbol:\n\n    \
         x += 1",
    ),
];
