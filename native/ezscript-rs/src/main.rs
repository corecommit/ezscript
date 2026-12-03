//! `ezscript-rs <file.ez>` command-line entry point.
//!
//! The interpreter runs on a thread with a large stack: EzScript
//! recursion consumes native stack quickly, and the interpreter's own
//! MAX_CALL_DEPTH guard (not an OS stack overflow) should be the limit.

use std::io::Write;
use std::process::ExitCode;

use ezscript_rs::ast::EzErr;
use ezscript_rs::Interp;

const STACK_SIZE: usize = 64 * 1024 * 1024;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        eprintln!("Usage: ezscript-rs <file.ez>");
        return ExitCode::from(1);
    }
    let file = args[1].clone();
    if !file.ends_with(".ez") {
        eprintln!("Error: EzScript files must end with .ez");
        return ExitCode::from(1);
    }

    let source = match std::fs::read_to_string(&file) {
        Ok(s) => s,
        Err(_) => {
            eprintln!("Error: File '{}' not found", file);
            return ExitCode::from(1);
        }
    };

    // Run on a big-stack thread; catch panics (stack overflow) too.
    let result: Result<Result<(), EzErr>, _> = std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn_scoped(s, || {
                let stdout = std::io::stdout();
                let mut out = stdout.lock();
                let mut interp = Interp::new(&mut out);
                let result = interp.run(&source);
                let _ = out.flush();
                result
            })
            .expect("spawn interpreter thread")
            .join()
    });

    match result {
        Ok(Ok(())) => ExitCode::SUCCESS,
        Ok(Err(e)) => {
            print_error(&e, &source);
            ExitCode::from(1)
        }
        Err(_) => {
            eprintln!();
            eprintln!("{}", "=".repeat(60));
            eprintln!("EzScript Error: the interpreter crashed (stack overflow");
            eprintln!("or internal bug) — please report this program as a bug.");
            eprintln!("{}\n", "=".repeat(60));
            ExitCode::from(1)
        }
    }
}

fn print_error(e: &EzErr, source: &str) {
    let lines: Vec<&str> = source.lines().collect();
    eprintln!();
    eprintln!("{}", "=".repeat(60));
    eprintln!("EzScript Error on line {}:", e.line);
    eprintln!("{}", "=".repeat(60));
    if e.line >= 1 && e.line <= lines.len() {
        let text = lines[e.line - 1].trim();
        eprintln!("  {}", text);
        eprintln!("  {}", "~".repeat(text.len()));
    }
    eprintln!();
    eprintln!("{}", e.message);
    eprintln!("{}\n", "=".repeat(60));
}
