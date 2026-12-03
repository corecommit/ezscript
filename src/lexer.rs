//! Tokenizer for EzScript.
//!
//! Unlike the old Python interpreter (which did string surgery on raw
//! lines), this produces a real token stream, including Python-style
//! `Newline`, `Indent` and `Dedent` tokens so the parser can consume
//! block structure directly. Every token carries its 1-based line and
//! column, which is what makes rustc-style error underlines possible.
//!
//! Natural-language operators (`is equal to`, `greater than`, `not in`,
//! ...) are merged into single tokens in a post-pass over the word
//! tokens, so `x greater than 5` and `x > 5` produce the same tokens.

use crate::ast::fmt_number;
use crate::diagnostics::{code, EzErr};

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Newline,
    Indent,
    Dedent,
    Ident(String),
    Number(f64),
    Str(String),
    Plus,
    Minus,
    Star,
    Slash,
    DoubleSlash,
    Percent,
    DoubleStar,
    EqEq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    /// `not in` (the merged natural-language form)
    NotIn,
    Assign,
    /// `.` for method calls: `xs.append(1)`
    Dot,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Colon,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: Tok,
    pub line: usize,
    /// 1-based column of the first character of the token.
    pub col: usize,
}

/// Natural-language comparison operators, longest pattern first: at each
/// position the first matching pattern wins.
const NL_OPERATORS: &[(&[&str], Tok)] = &[
    (&["is", "not", "equal", "to"], Tok::Ne),
    (&["greater", "or", "equal", "to"], Tok::Ge),
    (&["lesser", "or", "equal", "to"], Tok::Le),
    (&["is", "equal", "to"], Tok::EqEq),
    (&["not", "equal", "to"], Tok::Ne),
    (&["greater", "than"], Tok::Gt),
    (&["less", "than"], Tok::Lt),
    (&["is", "not"], Tok::Ne),
    (&["not", "in"], Tok::NotIn),
    (&["is"], Tok::EqEq),
];

const TAB_WIDTH: usize = 4;

pub fn tokenize(src: &str) -> Result<Vec<Token>, EzErr> {
    let mut tokens: Vec<Token> = Vec::new();
    let mut indents: Vec<usize> = vec![0];

    for (idx, raw_line) in src.lines().enumerate() {
        let line_no = idx + 1;

        // Blank and comment-only lines produce no tokens at all.
        let trimmed_start = raw_line.len() - raw_line.trim_start().len();
        let content = &raw_line[trimmed_start..];
        if content.trim().is_empty() || content.trim_start().starts_with('#') {
            continue;
        }

        // Indentation transition: Dedents / Indent before the line's tokens.
        let width = indent_width(&raw_line[..trimmed_start], line_no)?;
        if width > *indents.last().unwrap() {
            indents.push(width);
            tokens.push(Token { kind: Tok::Indent, line: line_no, col: 1 });
        } else if width < *indents.last().unwrap() {
            while width < *indents.last().unwrap() {
                indents.pop();
                tokens.push(Token { kind: Tok::Dedent, line: line_no, col: 1 });
            }
            if width != *indents.last().unwrap() {
                return Err(EzErr::new(
                    code::UNINDENT_MISMATCH,
                    line_no,
                    "unindent does not match any outer indentation level",
                )
                .with_help(
                    "every block must close at exactly one of the open \
                     indentation levels; use consistent spaces (4 per level)",
                ));
            }
        }

        tokenize_line(content, line_no, &mut tokens)?;
        tokens.push(Token { kind: Tok::Newline, line: line_no, col: 1 });
    }

    // Close any still-open blocks at end of file.
    let line = src.lines().count() + 1;
    while indents.len() > 1 {
        indents.pop();
        tokens.push(Token { kind: Tok::Dedent, line, col: 1 });
    }

    Ok(merge_nl_operators(tokens))
}

fn indent_width(prefix: &str, line_no: usize) -> Result<usize, EzErr> {
    let mut width = 0;
    for ch in prefix.chars() {
        match ch {
            ' ' => width += 1,
            '\t' => width = (width / TAB_WIDTH + 1) * TAB_WIDTH,
            _ => {
                return Err(EzErr::new(
                    code::UNEXPECTED_CHARACTER,
                    line_no,
                    format!("unexpected character {:?} in indentation", ch),
                ))
            }
        }
    }
    Ok(width)
}

fn tokenize_line(line: &str, line_no: usize, tokens: &mut Vec<Token>) -> Result<(), EzErr> {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let col = i + 1;
        if ch == ' ' || ch == '\t' || ch == '\r' {
            i += 1;
            continue;
        }
        if ch == '#' {
            break; // inline comment until end of line
        }
        if ch == '"' || ch == '\'' {
            let (text, next) = scan_string(&chars, i, line_no, col)?;
            tokens.push(Token { kind: Tok::Str(text), line: line_no, col });
            i = next;
            continue;
        }
        if ch.is_ascii_digit() {
            let (value, next) = scan_number(&chars, i, line_no, col)?;
            tokens.push(Token { kind: Tok::Number(value), line: line_no, col });
            i = next;
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            tokens.push(Token { kind: Tok::Ident(word), line: line_no, col });
            continue;
        }
        let (kind, len) = scan_symbol(&chars, i, line_no, col)?;
        tokens.push(Token { kind, line: line_no, col });
        i += len;
    }
    Ok(())
}

fn scan_symbol(
    chars: &[char],
    i: usize,
    line_no: usize,
    col: usize,
) -> Result<(Tok, usize), EzErr> {
    let one = chars[i];
    if i + 1 < chars.len() {
        let two = (one, chars[i + 1]);
        match two {
            ('*', '*') => return Ok((Tok::DoubleStar, 2)),
            ('/', '/') => return Ok((Tok::DoubleSlash, 2)),
            ('=', '=') => return Ok((Tok::EqEq, 2)),
            ('!', '=') => return Ok((Tok::Ne, 2)),
            ('<', '=') => return Ok((Tok::Le, 2)),
            ('>', '=') => return Ok((Tok::Ge, 2)),
            _ => {}
        }
    }
    // Note: `x += 1` lexes as `x` `+` `=` `1` (Plus followed by Assign);
    // the statement parser combines the pair into an augmented assignment.
    let one_kind = match one {
        '+' => Tok::Plus,
        '-' => Tok::Minus,
        '*' => Tok::Star,
        '/' => Tok::Slash,
        '%' => Tok::Percent,
        '=' => Tok::Assign,
        '<' => Tok::Lt,
        '>' => Tok::Gt,
        '.' => Tok::Dot,
        '(' => Tok::LParen,
        ')' => Tok::RParen,
        '[' => Tok::LBracket,
        ']' => Tok::RBracket,
        '{' => Tok::LBrace,
        '}' => Tok::RBrace,
        ',' => Tok::Comma,
        ':' => Tok::Colon,
        '!' => {
            return Err(EzErr::new(
                code::UNEXPECTED_CHARACTER,
                line_no,
                "unexpected '!'",
            )
            .at(col, 1)
            .with_help(
                "use `not` for negation, and `not equal to` or `!=` \
                 for inequality",
            ))
        }
        other => {
            return Err(
                EzErr::new(
                    code::UNEXPECTED_CHARACTER,
                    line_no,
                    format!("unexpected character {:?}", other),
                )
                .at(col, 1),
            )
        }
    };
    Ok((one_kind, 1))
}

/// Scan a string literal starting at `chars[i]` (the opening quote).
/// Returns the unescaped content and the index just past the closing quote.
fn scan_string(
    chars: &[char],
    i: usize,
    line_no: usize,
    col: usize,
) -> Result<(String, usize), EzErr> {
    let quote = chars[i];
    let mut out = String::new();
    let mut j = i + 1;
    while j < chars.len() {
        let ch = chars[j];
        if ch == '\\' && j + 1 < chars.len() {
            let next = chars[j + 1];
            match next {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                '\'' => out.push('\''),
                // Unknown escapes are kept verbatim.
                other => {
                    out.push('\\');
                    out.push(other);
                }
            }
            j += 2;
            continue;
        }
        if ch == quote {
            return Ok((out, j + 1));
        }
        out.push(ch);
        j += 1;
    }
    Err(EzErr::new(
        code::UNTERMINATED_STRING,
        line_no,
        "unterminated string literal",
    )
    .at(col, 1)
    .with_help(
        "add the closing quote on the same line; escape a quote inside \
         the string with \\\" (or \\' for single quotes)",
    ))
}

fn scan_number(
    chars: &[char],
    i: usize,
    line_no: usize,
    col: usize,
) -> Result<(f64, usize), EzErr> {
    let start = i;
    let mut j = i;
    while j < chars.len() && chars[j].is_ascii_digit() {
        j += 1;
    }
    if j < chars.len() && chars[j] == '.' && j + 1 < chars.len()
        && chars[j + 1].is_ascii_digit()
    {
        j += 1;
        while j < chars.len() && chars[j].is_ascii_digit() {
            j += 1;
        }
    }
    let text: String = chars[start..j].iter().collect();
    if j < chars.len() && chars[j] == '.' {
        return Err(EzErr::new(
            code::INVALID_NUMBER,
            line_no,
            format!("invalid number '{}.'", text),
        )
        .at(col, j - start + 1)
        .with_help("a number needs digits after the dot: `1.5`, not `1.`"));
    }
    text.parse::<f64>()
        .map(|n| (n, j))
        .map_err(|_| {
            EzErr::new(
                code::INVALID_NUMBER,
                line_no,
                format!("invalid number '{}'", text),
            )
            .at(col, j - start)
        })
}

/// Merge natural-language comparison words into single tokens:
/// `x is equal to 5` becomes `x == 5`, `a not in b` becomes `a NotIn b`.
fn merge_nl_operators(tokens: Vec<Token>) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::with_capacity(tokens.len());
    let mut i = 0;
    'outer: while i < tokens.len() {
        if let Tok::Ident(first) = &tokens[i].kind {
            for (pattern, op) in NL_OPERATORS {
                if pattern[0] != first.as_str() {
                    continue;
                }
                if i + pattern.len() <= tokens.len() {
                    let matches = (0..pattern.len()).all(|k| {
                        matches!(&tokens[i + k].kind, Tok::Ident(w) if w == pattern[k])
                    });
                    if matches {
                        out.push(Token {
                            kind: op.clone(),
                            line: tokens[i].line,
                            col: tokens[i].col,
                        });
                        i += pattern.len();
                        continue 'outer;
                    }
                }
            }
        }
        out.push(tokens[i].clone());
        i += 1;
    }
    out
}

/// Human-readable name of a token, for error messages.
pub fn describe(tok: &Tok) -> String {
    match tok {
        Tok::Newline => "end of line".into(),
        Tok::Indent | Tok::Dedent => "end of block".into(),
        Tok::Ident(w) => format!("'{}'", w),
        Tok::Number(n) => format!("number {}", n),
        Tok::Str(_) => "a string".into(),
        other => format!("'{}'", tok_symbol(other)),
    }
}

/// The character length of a token, for underlining it in errors.
pub fn token_len(tok: &Tok) -> usize {
    match tok {
        Tok::Ident(w) => w.chars().count().max(1),
        Tok::Number(n) => fmt_number(*n).len().max(1),
        Tok::Str(s) => s.chars().count().max(1),
        other => tok_symbol(other).len().max(1),
    }
}

fn tok_symbol(tok: &Tok) -> &'static str {
    match tok {
        Tok::Plus => "+",
        Tok::Minus => "-",
        Tok::Star => "*",
        Tok::Slash => "/",
        Tok::DoubleSlash => "//",
        Tok::Percent => "%",
        Tok::DoubleStar => "**",
        Tok::EqEq => "==",
        Tok::Ne => "!=",
        Tok::Lt => "<",
        Tok::Gt => ">",
        Tok::Le => "<=",
        Tok::Ge => ">=",
        Tok::NotIn => "not in",
        Tok::Assign => "=",
        Tok::Dot => ".",
        Tok::LParen => "(",
        Tok::RParen => ")",
        Tok::LBracket => "[",
        Tok::RBracket => "]",
        Tok::LBrace => "{",
        Tok::RBrace => "}",
        Tok::Comma => ",",
        Tok::Colon => ":",
        _ => "?",
    }
}
