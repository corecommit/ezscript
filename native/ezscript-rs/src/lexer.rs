//! Tokenizer for EzScript.
//!
//! Unlike the Python interpreter (which does string surgery on raw lines),
//! this produces a real token stream, including Python-style `Newline`,
//! `Indent` and `Dedent` tokens so the parser can consume block structure
//! directly.
//!
//! Natural-language operators (`is equal to`, `greater than`, ...) are
//! merged into single comparison tokens in a post-pass over the word
//! tokens, so `x greater than 5` and `x > 5` produce the same tokens.

use crate::ast::EzErr;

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
    Assign,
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
            tokens.push(Token { kind: Tok::Indent, line: line_no });
        } else if width < *indents.last().unwrap() {
            while width < *indents.last().unwrap() {
                indents.pop();
                tokens.push(Token { kind: Tok::Dedent, line: line_no });
            }
            if width != *indents.last().unwrap() {
                return Err(EzErr::new(
                    "unindent does not match any outer indentation level",
                    line_no,
                ));
            }
        }

        tokenize_line(content, line_no, &mut tokens)?;
        tokens.push(Token { kind: Tok::Newline, line: line_no });
    }

    // Close any still-open blocks at end of file.
    let line = src.lines().count() + 1;
    while indents.len() > 1 {
        indents.pop();
        tokens.push(Token { kind: Tok::Dedent, line });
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
                    format!("unexpected character {:?} in indentation", ch),
                    line_no,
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
        if ch == ' ' || ch == '\t' || ch == '\r' {
            i += 1;
            continue;
        }
        if ch == '#' {
            break; // inline comment until end of line
        }
        if ch == '"' || ch == '\'' {
            let (text, next) = scan_string(&chars, i, line_no)?;
            tokens.push(Token { kind: Tok::Str(text), line: line_no });
            i = next;
            continue;
        }
        if ch.is_ascii_digit() {
            let (value, next) = scan_number(&chars, i, line_no)?;
            tokens.push(Token { kind: Tok::Number(value), line: line_no });
            i = next;
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            tokens.push(Token { kind: Tok::Ident(word), line: line_no });
            continue;
        }
        let (kind, len) = scan_symbol(&chars, i, line_no)?;
        tokens.push(Token { kind, line: line_no });
        i += len;
    }
    Ok(())
}

fn scan_symbol(chars: &[char], i: usize, line_no: usize) -> Result<(Tok, usize), EzErr> {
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
                "unexpected '!' — use `not` for negation",
                line_no,
            ))
        }
        other => {
            return Err(EzErr::new(
                format!("unexpected character {:?}", other),
                line_no,
            ))
        }
    };
    Ok((one_kind, 1))
}

/// Scan a string literal starting at `chars[i]` (the opening quote).
/// Returns the unescaped content and the index just past the closing quote.
fn scan_string(chars: &[char], i: usize, line_no: usize) -> Result<(String, usize), EzErr> {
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
                // Unknown escapes are kept verbatim, like the Python
                // interpreter.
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
    Err(EzErr::new("unterminated string literal", line_no))
}

fn scan_number(chars: &[char], i: usize, line_no: usize) -> Result<(f64, usize), EzErr> {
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
    text.parse::<f64>()
        .map(|n| (n, j))
        .map_err(|_| EzErr::new(format!("invalid number '{}'", text), line_no))
}

/// Merge natural-language comparison words into single tokens:
/// `x is equal to 5` becomes `x == 5`.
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
