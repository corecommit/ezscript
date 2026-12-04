//! `ez` — the EzScript interpreter command line.
//!
//! ```
//! ez main.ez            run a program
//! ez                    interactive REPL
//! ez --explain EZ002    long-form explanation of an error code
//! ez --time main.ez     run a program and print how long it took
//! ez --version
//! ```
//!
//! The interpreter runs on a thread with a large stack: EzScript
//! recursion consumes native stack quickly, and the interpreter's own
//! MAX_CALL_DEPTH guard (not an OS stack overflow) should be the limit.
//! The AST uses `Rc`, so parsing happens inside that thread too (only
//! `String`s cross the boundary).

use std::io::{IsTerminal, Write};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use ezscript::diagnostics::{self, Palette};
use ezscript::interp::Flow;
use ezscript::lexer;
use ezscript::parser::Parser;
use ezscript::{EzErr, Interp};

const STACK_SIZE: usize = 64 * 1024 * 1024;

const USAGE: &str = "\
ez 1.0.0 — the EzScript interpreter

USAGE:
    ez <file.ez>              run an EzScript program
    ez                        interactive REPL (type `help` inside)
    ez --time <file.ez>       run a program, then print "Time took to execute"
    ez --explain <CODE>       explain an error code (e.g. ez --explain EZ002)
    ez --version | -V         print the version
    ez --help | -h            this help

OPTIONS:
    --time, -t                print "Time took to execute: ..." to stderr after
                              the program finishes (lex + parse + run; process
                              start-up is not counted)
    --color <when>            `auto` (default), `always` or `never`

EXAMPLES:
    ez main.ez                run main.ez in the current directory
    ez --time main.ez         same, and report the execution time
    ez --explain EZ006        why does `let x 5` not work?
";

#[derive(Clone, Copy)]
enum ColorMode {
    Auto,
    Always,
    Never,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();

    let mut file: Option<String> = None;
    let mut color_arg: Option<String> = None;
    let mut explain: Option<String> = None;
    let mut show_time = false;

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--version" | "-V" => {
                println!("ez 1.0.0 (EzScript interpreter)");
                return ExitCode::SUCCESS;
            }
            "--help" | "-h" => {
                print!("{}", full_help());
                return ExitCode::SUCCESS;
            }
            "--time" | "-t" => show_time = true,
            "--color" => {
                i += 1;
                match args.get(i) {
                    Some(v) => color_arg = Some(v.clone()),
                    None => {
                        eprintln!("error: --color needs a value: auto, always or never");
                        return ExitCode::from(2);
                    }
                }
            }
            "--explain" => {
                i += 1;
                match args.get(i) {
                    Some(v) => explain = Some(v.clone()),
                    None => {
                        eprintln!(
                            "error: --explain needs an error code, e.g. --explain EZ002"
                        );
                        return ExitCode::from(2);
                    }
                }
            }
            other => {
                if let Some(code) = other.strip_prefix("--explain=") {
                    explain = Some(code.to_string());
                } else if let Some(value) = other.strip_prefix("--color=") {
                    color_arg = Some(value.to_string());
                } else if other.starts_with('-') {
                    eprintln!("error: unknown option '{}'", other);
                    eprintln!();
                    print!("{}", USAGE);
                    return ExitCode::from(2);
                } else if file.is_none() {
                    file = Some(other.to_string());
                } else {
                    eprintln!("error: unexpected extra argument '{}'", other);
                    return ExitCode::from(2);
                }
            }
        }
        i += 1;
    }

    if let Some(code) = explain {
        return explain_code(&code);
    }

    let mode = match color_arg.as_deref() {
        None | Some("auto") => ColorMode::Auto,
        Some("always") => ColorMode::Always,
        Some("never") => ColorMode::Never,
        Some(other) => {
            eprintln!(
                "error: unknown --color value '{}' (use auto, always or never)",
                other
            );
            return ExitCode::from(2);
        }
    };

    match file {
        None => repl(mode),
        Some(file) => run_file(&file, mode, show_time),
    }
}

fn stderr_is_tty() -> bool {
    std::io::stderr().is_terminal()
}

fn stdout_is_tty() -> bool {
    std::io::stdout().is_terminal()
}

fn palette_for(mode: ColorMode, tty: bool) -> Palette {
    Palette {
        enabled: match mode {
            ColorMode::Always => true,
            ColorMode::Never => false,
            ColorMode::Auto => {
                std::env::var_os("NO_COLOR").is_none() && tty
            }
        },
    }
}

fn full_help() -> String {
    let mut out = String::from(USAGE);
    out.push_str(
        "\nSTATEMENTS\n\
         \x20 let x be 5          print(x, y)           x += 1\n\
         \x20 if cond: elif cond: else:                loop 5 times:\n\
         \x20 while cond:         for each item in xs:  function f(a, b = 1):\n\
         \x20 return value        break / continue      throw \"message\"\n\
         \x20 try: catch e:       wait 2 seconds\n\
         \x20 write \"text\" to file \"out.txt\"            let text be read file \"in.txt\"\n\n",
    );
    out.push_str("BUILT-INS\n    ");
    out.push_str(&ezscript::builtins::BUILTINS.join(", "));
    out.push_str("\n\nMETHODS\n    \
                  strings: upper, lower, trim, split, contains, starts_with, ends_with, replace\n    \
                  lists:   append, pop, insert, remove, index, count, contains, reverse, sort, join\n    \
                  dicts:   keys, values, contains, get, remove\n\n");
    out.push_str("ERRORS\n    Every error has a code; `ez --explain <CODE>` explains how to fix it.\n");
    out
}

fn explain_code(code: &str) -> ExitCode {
    match diagnostics::explain(code) {
        Some(text) => {
            println!("{}:\n", code);
            for line in text.lines() {
                println!("  {}", line);
            }
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("error: unknown error code '{}' — known codes:", code);
            let all = diagnostics::all_codes();
            for chunk in all.chunks(8) {
                eprintln!("  {}", chunk.join("  "));
            }
            ExitCode::from(2)
        }
    }
}

fn run_file(file: &str, mode: ColorMode, show_time: bool) -> ExitCode {
    if !file.ends_with(".ez") {
        eprintln!("error: EzScript files must end with .ez");
        return ExitCode::from(2);
    }
    let source = match std::fs::read_to_string(file) {
        Ok(s) => s,
        Err(_) => {
            eprintln!("error: file '{}' not found", file);
            return ExitCode::from(2);
        }
    };

    let file = file.to_string();
    let palette = palette_for(mode, stderr_is_tty());
    let result: Result<ExitCode, _> = std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn_scoped(s, move || {
                let start = Instant::now();
                let code = run_source(&source, &file, &palette);
                if show_time {
                    // stderr, so piped program output stays clean.
                    eprintln!("Time took to execute: {}", format_duration(start.elapsed()));
                }
                code
            })
            .expect("spawn interpreter thread")
            .join()
    });

    match result {
        Ok(code) => code,
        Err(_) => {
            eprintln!("error: the interpreter crashed (stack overflow or internal bug)");
            eprintln!("       please report this program as a bug");
            ExitCode::from(101)
        }
    }
}

/// Human-friendly duration: `850 ns`, `12.345 µs`, `3.210 ms`, `1.500 s`.
fn format_duration(d: Duration) -> String {
    let ns = d.as_nanos();
    if ns < 1_000 {
        format!("{} ns", ns)
    } else if ns < 1_000_000 {
        format!("{:.3} µs", ns as f64 / 1_000.0)
    } else if ns < 1_000_000_000 {
        format!("{:.3} ms", ns as f64 / 1_000_000.0)
    } else {
        format!("{:.3} s", d.as_secs_f64())
    }
}

/// Tokenize, parse and run a whole program; returns the process exit
/// code. Runs on the interpreter thread (see STACK_SIZE).
fn run_source(source: &str, file: &str, palette: &Palette) -> ExitCode {
    // Parse with recovery so several mistakes are reported in one run.
    let tokens = match lexer::tokenize(source) {
        Ok(tokens) => tokens,
        Err(e) => {
            diagnostics::print_all(&[e], source, file, &mut std::io::stderr(), palette);
            return ExitCode::from(1);
        }
    };
    let mut parser = Parser::new(tokens);
    let (stmts, parse_errors) = parser.parse_program_recovering();
    if !parse_errors.is_empty() {
        diagnostics::print_all(
            &parse_errors,
            source,
            file,
            &mut std::io::stderr(),
            palette,
        );
        return ExitCode::from(1);
    }

    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let mut interp = Interp::new(&mut out);
    let outcome = match interp.exec_program(&stmts) {
        Ok(_) => Ok(()),
        Err(Flow::Return(_)) => Ok(()),
        Err(Flow::Error(e)) => Err(e),
        Err(Flow::Break | Flow::Continue) => Ok(()),
    };
    let _ = out.flush();

    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            diagnostics::print_all(&[e], source, file, &mut std::io::stderr(), palette);
            ExitCode::from(1)
        }
    }
}

fn repl(mode: ColorMode) -> ExitCode {
    let palette = palette_for(mode, stdout_is_tty());
    let result: Result<Result<(), EzErr>, _> = std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn_scoped(s, move || {
                let stdout = std::io::stdout();
                let mut out = stdout.lock();
                let stdin = std::io::stdin();
                let mut input = stdin.lock();
                let mut interp = Interp::new(&mut out);
                let result = interp.repl(&mut input, &palette);
                let _ = out.flush();
                result
            })
            .expect("spawn repl thread")
            .join()
    });

    match result {
        Ok(Ok(())) => ExitCode::SUCCESS, // EOF / exit is a clean exit
        Ok(Err(e)) => {
            eprintln!("error: {}", e.message);
            ExitCode::from(1)
        }
        Err(_) => {
            eprintln!("error: the interpreter crashed (stack overflow or internal bug)");
            ExitCode::from(101)
        }
    }
}
