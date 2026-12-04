//! Integration tests for the EzScript interpreter (`ez`).

use std::io::BufReader;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use ezscript::ast::Value;
use ezscript::diagnostics::{self, Palette};
use ezscript::{EzErr, Interp};

/// EzScript calls consume native stack; run every program on a thread
/// with a generous stack so MAX_CALL_DEPTH (not the OS) is the limit.
const STACK_SIZE: usize = 64 * 1024 * 1024;

fn run(src: &str) -> String {
    let mut buf: Vec<u8> = Vec::new();
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn_scoped(s, || {
                let mut interp = Interp::new(&mut buf);
                if let Err(e) = interp.run(src) {
                    panic!("unexpected error: {} (line {})", e.message, e.line);
                }
            })
            .expect("spawn test thread")
            .join()
            .expect("test thread");
    });
    String::from_utf8(buf).expect("output is utf-8")
}

fn run_err(src: &str) -> EzErr {
    let mut buf: Vec<u8> = Vec::new();
    let mut error: Option<EzErr> = None;
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn_scoped(s, || {
                let mut interp = Interp::new(&mut buf);
                match interp.run(src) {
                    Ok(()) => panic!(
                        "expected an error, got output: {}",
                        String::from_utf8_lossy(&buf)
                    ),
                    Err(e) => error = Some(e),
                }
            })
            .expect("spawn test thread")
            .join()
            .expect("test thread");
    });
    error.expect("an error")
}

/// Run a REPL session: feed `lines`, return the full captured output.
fn run_repl(input: &str) -> String {
    let mut buf: Vec<u8> = Vec::new();
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn_scoped(s, || {
                let mut interp = Interp::new(&mut buf);
                let reader = input.as_bytes();
                let mut input = BufReader::new(reader);
                interp
                    .repl(&mut input, &Palette::plain())
                    .expect("repl session");
            })
            .expect("spawn test thread")
            .join()
            .expect("test thread");
    });
    String::from_utf8(buf).expect("output is utf-8")
}

fn ez_binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ez"))
}

// --- basics -------------------------------------------------------------

#[test]
fn let_print_and_interpolation() {
    assert_eq!(run("let x be 5\nprint(x)"), "5\n");
    assert_eq!(
        run("let name be \"Ez\"\nprint(\"hi {name}!\")"),
        "hi Ez!\n"
    );
}
#[test]
fn interpolation_of_expressions() {
    let out = run(
        "let scores be [72, 88, 95]\n\
         print(\"third: {scores[2]}, best: {max(scores)}\")",
    );
    assert_eq!(out, "third: 95, best: 95\n");
}

#[test]
fn string_concat_and_escapes() {
    assert_eq!(run("print(\"cat\" + \"dog\")"), "catdog\n");
    assert_eq!(run("print(\"a\\tb\")"), "a\tb\n");
    assert_eq!(run("print(\"back\\\\slash\")"), "back\\slash\n");
    assert_eq!(run("print(\"quote: \\\"q\\\"\")"), "quote: \"q\"\n");
}

#[test]
fn natural_language_operators_stay_out_of_strings() {
    assert_eq!(
        run("let name be \"Sam\"\nprint(name + \" is \" + name)"),
        "Sam is Sam\n"
    );
    assert_eq!(run("print(\"the flag is true\")"), "the flag is true\n");
}

#[test]
fn natural_language_comparisons() {
    let src = "let a be 5\nlet b be 3\nprint(a greater than b, \
               a less than b, a is equal to 5, a not equal to b, \
               a greater or equal to 5, a lesser or equal to 4, \
               a is not b, a is b)";
    assert_eq!(run(src), "True False True True True False True False\n");
}

#[test]
fn arithmetic() {
    assert_eq!(
        run("print(2 + 3 * 4, (2 + 3) * 4, 10 / 4, 10 // 4, 10 % 4, \
             2 ** 10, -2 ** 2, 7 % 3, -7 % 3)"),
        "14 20 2.5 2 2 1024 -4 1 2\n",
    );
}

#[test]
fn whole_numbers_print_without_trailing_zero() {
    assert_eq!(run("print(8 / 2)"), "4\n");
    assert_eq!(run("print(10 / 4)"), "2.5\n");
}

#[test]
fn augmented_assignment_all_operators() {
    assert_eq!(
        run("let x be 2\nx += 3\nx *= 4\nx -= 2\nx //= 3\nx %= 4\nx **= 3\nprint(x)"),
        "8\n",
    );
}

// --- control flow -------------------------------------------------------

#[test]
fn if_elif_else() {
    let out = run(
        "let x be 2\n\
         if x greater than 5:\n    print(\"a\")\n\
         elif x greater than 1:\n    print(\"b\")\n\
         else:\n    print(\"c\")\n",
    );
    assert_eq!(out, "b\n");
}

#[test]
fn if_then_syntax() {
    assert_eq!(run("if 1 less than 2 then\n    print(\"yes\")"), "yes\n");
}

#[test]
fn comment_between_if_and_else() {
    let out = run(
        "let x be 1\n\
         if x greater than 5:\n    print(\"big\")\n\
         # a comment in between\n\
         else:\n    print(\"small\")\n",
    );
    assert_eq!(out, "small\n");
}

#[test]
fn loop_times_with_loop_index() {
    assert_eq!(
        run("loop 3 times:\n    print(\"hi {loop_index}\")"),
        "hi 0\nhi 1\nhi 2\n"
    );
}

#[test]
fn nested_loop_index_is_not_clobbered() {
    let out = run(
        "loop 2 times:\n\
         \x20   loop 3 times:\n        print(\"in\")\n\
         \x20   print(\"outer is {loop_index}\")\n",
    );
    assert_eq!(out, "in\nin\nin\nouter is 0\nin\nin\nin\nouter is 1\n");
}

#[test]
fn while_loop() {
    let out = run(
        "let counter be 3\nwhile counter greater than 0:\n    print(counter)\n    let counter be counter - 1\n",
    );
    assert_eq!(out, "3\n2\n1\n");
}

#[test]
fn for_each_over_list_and_string() {
    assert_eq!(run("for each x in [1, 2]:\n    print(x)"), "1\n2\n");
    assert_eq!(run("for each c in \"ab\":\n    print(c)"), "a\nb\n");
    assert_eq!(run("for each i in range(3):\n    print(i)"), "0\n1\n2\n");
}

#[test]
fn break_and_continue() {
    let out = run(
        "loop 5 times:\n\
         \x20   if loop_index is equal to 1:\n        continue\n\
         \x20   if loop_index is equal to 3:\n        break\n\
         \x20   print(loop_index)\n",
    );
    assert_eq!(out, "0\n2\n");
}

#[test]
fn chained_comparisons() {
    assert_eq!(run("let x be 5\nprint(1 less than x less than 10)"), "True\n");
    assert_eq!(run("let x be 50\nprint(1 less than x less than 10)"), "False\n");
    // every operand is evaluated once (no double-evaluation errors)
    assert_eq!(
        run("let calls be 0\nfunction id(x):\n    let calls be calls + 1\n    return x\nprint(1 less than id(5) less than 10, calls)"),
        "True 1\n"
    );
}

#[test]
fn in_and_not_in() {
    assert_eq!(
        run("let xs be [1, 2, 3]\nprint(2 in xs, 9 in xs, 9 not in xs)"),
        "True False True\n",
    );
    assert_eq!(
        run("print(\"Ez\" in \"EzScript\", \"py\" in \"EzScript\")"),
        "True False\n"
    );
    assert_eq!(
        run("let d be {\"a\": 1}\nprint(\"a\" in d, \"b\" in d, \"b\" not in d)"),
        "True False True\n",
    );
}

// --- functions ----------------------------------------------------------

#[test]
fn functions_defaults_and_recursion() {
    let out = run(
        "function double(x):\n    return x * 2\n\
         function greet(name, greeting = \"Hello\"):\n    return greeting + \", \" + name\n\
         function fib(n):\n    if n less than 2:\n        return n\n    return fib(n - 1) + fib(n - 2)\n\
         print(double(21))\nprint(greet(\"Ez\"))\nprint(greet(\"Ez\", \"Hi\"))\nprint(fib(10))\n",
    );
    assert_eq!(out, "42\nHello, Ez\nHi, Ez\n55\n");
}

#[test]
fn multiple_return_values_unpack() {
    let out = run(
        "function two():\n    return 1, 2\nlet a, b be two()\nprint(a + b)\n",
    );
    assert_eq!(out, "3\n");
}

#[test]
fn too_many_arguments_is_an_error() {
    let e = run_err("function f(a):\n    return a\nprint(f(1, 2))");
    assert!(e.message.contains("takes 1 argument"), "got: {}", e.message);
}

#[test]
fn missing_parameter_is_an_error() {
    let e = run_err("function f(a, b):\n    return a\nprint(f(1))");
    assert!(e.message.contains("Missing required parameter: b"), "got: {}", e.message);
}

#[test]
fn infinite_recursion_is_caught() {
    let e = run_err("function f(x):\n    return f(x)\nf(1)");
    assert!(e.message.contains("maximum call depth"), "got: {}", e.message);
}

// --- errors -------------------------------------------------------------

#[test]
fn throw_and_try_catch() {
    let out = run(
        "try:\n    throw \"boom\"\ncatch e:\n    print(\"caught: \" + e)\n",
    );
    assert_eq!(out, "caught: boom\n");
}

#[test]
fn catch_catches_runtime_errors() {
    assert_eq!(
        run("try:\n    let x be 1 / 0\ncatch e:\n    print(e)\n"),
        "Cannot divide by zero\n"
    );
}

#[test]
fn try_without_catch_is_an_error() {
    let e = run_err("try:\n    print(\"x\")\nprint(\"after\")");
    assert!(e.message.contains("catch"), "got: {}", e.message);
}

#[test]
fn throw_errors_have_the_thrown_code() {
    let e = run_err("throw \"kaboom\"");
    assert_eq!(e.code, diagnostics::code::THROWN);
    assert_eq!(e.message, "kaboom");
}

// --- data structures ----------------------------------------------------

#[test]
fn lists_indexing_and_concat() {
    assert_eq!(
        run("let xs be [1, 2, 3]\nprint(xs[0], xs[2], xs[-1])"),
        "1 3 3\n"
    );
    assert_eq!(run("print([1, 2] + [3])"), "[1, 2, 3]\n");
}

#[test]
fn multiline_list_and_dict_literals() {
    let out = run(
        "let grid be [\n    [1, 2, 3],\n    [4, 5, 6]\n]\nprint(grid[1][2])\n",
    );
    assert_eq!(out, "6\n");
    let out = run(
        "let config be {\n    \"width\": 800,\n    \"height\": 600\n}\nprint(config[\"width\"])\n",
    );
    assert_eq!(out, "800\n");
}

#[test]
fn dict_literals_and_lookup() {
    assert_eq!(
        run("let d be {\"a\": 1, \"b\": 2}\nprint(d[\"a\"], d[\"b\"], len(d))"),
        "1 2 2\n",
    );
    assert_eq!(run("print({\"x\": 1})"), "{\"x\": 1}\n");
}

#[test]
fn dict_missing_key_is_a_clear_error() {
    let e = run_err("let d be {\"a\": 1}\nprint(d[\"nope\"])");
    assert_eq!(e.code, diagnostics::code::KEY_NOT_FOUND);
    assert!(e.message.contains("nope"), "got: {}", e.message);
}

#[test]
fn index_assignment_on_lists_and_dicts() {
    assert_eq!(
        run("let xs be [1, 2, 3]\nlet xs[0] be 9\nxs[1] += 10\nprint(xs)"),
        "[9, 12, 3]\n",
    );
    assert_eq!(
        run("let d be {\"a\": 1}\nlet d[\"b\"] be 2\nd[\"a\"] += 5\nprint(d[\"a\"], d[\"b\"], len(d))"),
        "6 2 2\n",
    );
}

#[test]
fn index_assignment_out_of_range() {
    let e = run_err("let xs be [1, 2]\nlet xs[9] be 1");
    assert_eq!(e.code, diagnostics::code::INDEX_OUT_OF_RANGE);
}

// --- methods ------------------------------------------------------------

#[test]
fn string_methods() {
    assert_eq!(run("print(\"  hi  \".trim())"), "hi\n");
    assert_eq!(run("print(\"hi\".upper())"), "HI\n");
    assert_eq!(run("print(\"HI\".lower())"), "hi\n");
    assert_eq!(run("print(\"a-b-c\".split(\"-\"))"), "[\"a\", \"b\", \"c\"]\n");
    assert_eq!(run("print(\"a b\".split())"), "[\"a\", \"b\"]\n");
    assert_eq!(run("print(\"hello\".contains(\"ell\"))"), "True\n");
    assert_eq!(run("print(\"hello\".starts_with(\"he\"))"), "True\n");
    assert_eq!(run("print(\"hello\".ends_with(\"lo\"))"), "True\n");
    assert_eq!(run("print(\"a\".replace(\"a\", \"b\"))"), "b\n");
}

#[test]
fn list_methods_mutate_in_place() {
    let out = run(
        "let xs be [3, 1, 2]\nxs.append(0)\nxs.sort()\nprint(xs)\nprint(xs.contains(1), xs.count(1), xs.index(2))\nxs.reverse()\nprint(xs)\nprint(xs.pop())\nprint(xs)",
    );
    assert_eq!(
        out,
        "[0, 1, 2, 3]\nTrue 1 2\n[3, 2, 1, 0]\n0\n[3, 2, 1]\n"
    );
}

#[test]
fn method_chains_work() {
    assert_eq!(
        run("print(\" b a \".trim().split().sort().join(\"-\"))"),
        "a-b\n"
    );
}

#[test]
fn list_join() {
    assert_eq!(
        run("print([\"a\", \"b\"].join(\", \"))"),
        "a, b\n"
    );
}

#[test]
fn dict_methods() {
    let out = run(
        "let d be {\"b\": 2, \"a\": 1}\n\
         print(d.keys().sort())\n\
         print(d.values())\n\
         print(d.contains(\"a\"), d.contains(\"z\"))\n\
         print(d.get(\"a\"), d.get(\"z\"), d.get(\"z\", 99))\n\
         print(d.remove(\"a\"), d)",
    );
    assert_eq!(
        out,
        "[\"a\", \"b\"]\n[2, 1]\nTrue False\n1 None 99\n1 {\"b\": 2}\n"
    );
}

#[test]
fn unknown_method_is_a_clear_error() {
    let e = run_err("let xs be [1]\nxs.frobnicate()");
    assert_eq!(e.code, diagnostics::code::UNKNOWN_NAME);
}

// --- graphics are planned, not silent -----------------------------------

#[test]
fn graphics_calls_give_a_planned_error() {
    let e = run_err("createWindow(400, 300, \"Hi\")");
    assert_eq!(e.code, diagnostics::code::GRAPHICS_UNAVAILABLE);
}

// --- files ---------------------------------------------------------------

#[test]
fn write_read_append_files() {
    let dir = std::env::temp_dir();
    let path = dir.join("ezscript_test_notes.txt");
    let path_str = path.to_str().unwrap();
    let out = run(&format!(
        "write \"one\" to file \"{p}\"\n\
         append \" two\" to file \"{p}\"\n\
         let content be read file \"{p}\"\n\
         print(content)\n",
        p = path_str
    ));
    assert_eq!(out, "one two\n");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn read_missing_file_is_a_clear_error() {
    let e = run_err("let c be read file \"/nonexistent/nope.ez\"");
    assert_eq!(e.code, diagnostics::code::FILE_NOT_FOUND);
}

// --- builtins ------------------------------------------------------------

#[test]
fn builtin_functions() {
    assert_eq!(
        run("print(len(\"abcd\"), len([1, 2]), abs(-3), max(1, 9, 4), min([2, 1]))"),
        "4 2 3 9 1\n"
    );
    assert_eq!(run("print(str(12) + \"x\", int(\"42\") + 1, float(\"2.5\"))"), "12x 43 2.5\n");
    assert_eq!(run("print(type(1), type(\"s\"), type([1]), type({\"a\": 1}))"),
               "number string list dictionary\n");
    assert_eq!(run("print(sorted([3, 1, 2]), sorted([\"b\", \"a\"]))"),
               "[1, 2, 3] [\"a\", \"b\"]\n");
    assert_eq!(run("print(round(2.5), round(3.5), round(2.4))"), "2 4 2\n");
}

// --- error reporting (rustc-style diagnostics) --------------------------

#[test]
fn undefined_variable_reports_line_and_code() {
    let e = run_err("let x be 1\nlet y be 2\nprint(nope)");
    assert_eq!(e.line, 3);
    assert_eq!(e.code, diagnostics::code::UNDEFINED_VARIABLE);
    assert!(e.message.contains("'nope'"), "got: {}", e.message);
}

#[test]
fn diagnostics_render_with_carets_and_help() {
    let src = "let x be 1\nlet y be undefined_thing + 1";
    let e = run_err(src);
    let text = diagnostics::render(&e, src, "main.ez", &Palette::plain());
    assert!(text.contains("error[EZ002]"), "got: {}", text);
    assert!(text.contains("--> main.ez:2"), "got: {}", text);
    assert!(text.contains("let y be undefined_thing + 1"), "got: {}", text);
    assert!(text.contains("^^^^"), "got: {}", text);
    assert!(text.contains("= help:"), "got: {}", text);
}

#[test]
fn plain_assignment_gets_a_targeted_error() {
    let e = run_err("let x be 5\nx = 6");
    assert_eq!(e.code, diagnostics::code::USE_LET_TO_ASSIGN);
    assert!(e.help.as_deref().unwrap_or("").contains("let x be value"),
            "got: {:?}", e.help);
}

#[test]
fn let_missing_be_gets_a_targeted_error() {
    let e = run_err("let x 5");
    assert_eq!(e.code, diagnostics::code::LET_MISSING_BE);
}

#[test]
fn print_without_parentheses_is_an_error() {
    let e = run_err("print \"hi\"");
    assert_eq!(e.code, diagnostics::code::PRINT_PARENS);
}

#[test]
fn unterminated_string_is_an_error() {
    let e = run_err("let s be \"never closed");
    assert_eq!(e.code, diagnostics::code::UNTERMINATED_STRING);
}

#[test]
fn divide_by_zero_code_and_help() {
    let e = run_err("print(1 / 0)");
    assert_eq!(e.code, diagnostics::code::DIVIDE_BY_ZERO);
    assert!(e.help.is_some());
}

#[test]
fn break_outside_loop_is_a_parse_error() {
    let e = run_err("print(\"x\")\nbreak");
    assert!(e.message.contains("break"), "got: {}", e.message);
}

#[test]
fn unknown_statement_is_an_error() {
    let e = run_err("frobnicate 1 2 3");
    assert!(
        e.message.contains("frobnicate") || e.message.contains("unexpected"),
        "got: {}",
        e.message
    );
}

#[test]
fn multiple_parse_errors_are_all_reported() {
    let tokens = ezscript::lexer::tokenize(
        "let x 5\nlet y be 1\nprint \"hi\"\nlet z be 2\n",
    )
    .expect("tokens");
    let mut parser = ezscript::parser::Parser::new(tokens);
    let (_stmts, errors) = parser.parse_program_recovering();
    assert_eq!(errors.len(), 2, "got: {:?}", errors.iter().map(|e| &e.message).collect::<Vec<_>>());
    assert_eq!(errors[0].code, diagnostics::code::LET_MISSING_BE);
    assert_eq!(errors[1].code, diagnostics::code::PRINT_PARENS);
}

// --- --explain ----------------------------------------------------------

#[test]
fn every_error_code_has_an_explanation() {
    // The codes used by the module and the explanation table must match.
    let all = diagnostics::all_codes();
    assert!(!all.is_empty());
    for code in all {
        assert!(diagnostics::explain(code).is_some());
    }
    assert!(diagnostics::explain("EZ002").unwrap().contains("Define it first"));
    assert!(diagnostics::explain("EZ999").is_none());
}

// --- REPL ---------------------------------------------------------------

#[test]
fn repl_runs_statements_and_remembers_variables() {
    let out = run_repl("let x be 5\nprint(x * 2)\nexit\n");
    assert!(out.contains("10"), "got: {}", out);
}

#[test]
fn repl_echoes_expression_values() {
    let out = run_repl("1 + 2\n\"a\" + \"b\"\nexit\n");
    assert!(out.contains("3"), "got: {}", out);
    assert!(out.contains("ab"), "got: {}", out);
}

#[test]
fn repl_continues_indented_blocks() {
    let out = run_repl(
        "loop 2 times:\n    print(\"hi {loop_index}\")\n\nprint(\"done\")\nexit\n",
    );
    assert!(out.contains("hi 0"), "got: {}", out);
    assert!(out.contains("hi 1"), "got: {}", out);
    assert!(out.contains("done"), "got: {}", out);
}

#[test]
fn repl_reports_errors_and_keeps_going() {
    let out = run_repl("print(nope)\nlet x be 1\nprint(x)\nexit\n");
    assert!(out.contains("error[EZ002]"), "got: {}", out);
    assert!(out.contains("1"), "got: {}", out);
}

#[test]
fn repl_help_lists_builtins() {
    let out = run_repl("help\nexit\n");
    assert!(out.contains("let"), "got: {}", out);
}

// --- examples, end to end -----------------------------------------------

#[test]
fn basics_example_end_to_end() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("Examples/basics.ez");
    let src = std::fs::read_to_string(&root).expect("Examples/basics.ez exists");
    let expected = "Welcome to EzScript v0.2\n\
                    You are using the beta version\n\
                    Loop index is 0\nLoop index is 1\nLoop index is 2\n\
                    Loop index is 3\nLoop index is 4\n\
                    3\n2\n1\nDone!\n";
    assert_eq!(run(&src), expected);
}

#[test]
fn all_examples_run_end_to_end() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Examples");
    let expected: Vec<(&str, Vec<&str>)> = vec![
        (
            "basics.ez",
            vec![
                "Welcome to EzScript v0.2",
                "You are using the beta version",
                "Done!",
            ],
        ),
        (
            "strings.ez",
            vec![
                "Hello from EzScript!",
                "SPACES AROUND",
                "[\"a\", \"b\", \"c\"]",
                "backslash: \\ and quote: \"",
            ],
        ),
        (
            "functions.ez",
            vec!["42", "Hello, EzScript!", "Welcome, EzScript!", "55"],
        ),
        (
            "lists_dicts.ez",
            vec![
                "third score: 95",
                "average: 79",
                "people: 3, Ada is now 37, Grace is 45",
                "keys: Ada, Alan, Grace",
                "missing key falls back: -1",
            ],
        ),
        (
            "errors.ez",
            vec![
                "caught: the network is down",
                "DISK FULL",
                "attempts: 2",
                "cannot divide by 0: Cannot divide by zero",
            ],
        ),
    ];
    for (name, must_contain) in expected {
        let src = std::fs::read_to_string(dir.join(name))
            .unwrap_or_else(|_| panic!("{} exists", name));
        let out = run(&src);
        for fragment in must_contain {
            assert!(out.contains(fragment), "{}: missing {:?} in:\n{}", name, fragment, out);
        }
    }
}

#[test]
fn files_example_runs_from_any_cwd() {
    // files.ez writes example_notes.txt next to the interpreter cwd;
    // run it from a temp directory to prove relative paths resolve from
    // the current directory.
    let dir = std::env::temp_dir().join("ezscript_files_example");
    std::fs::create_dir_all(&dir).expect("temp dir");
    let cwd = std::env::current_dir().expect("cwd");
    std::env::set_current_dir(&dir).expect("chdir");
    let cwd_copy = cwd.clone();
    let result = std::panic::catch_unwind(move || {
        let root = cwd_copy.join("Examples/files.ez");
        let src = std::fs::read_to_string(&root).expect("files.ez exists");
        run(&src)
    });
    std::env::set_current_dir(cwd).expect("restore cwd");
    let out = result.expect("example ran");
    assert!(out.contains("EzScript line 1"), "got: {}", out);
    assert!(out.contains("EzScript line 2"), "got: {}", out);
    let _ = std::fs::remove_dir_all(&dir);
}

// --- the `ez` binary -----------------------------------------------------

#[test]
fn binary_runs_a_file_and_matches_expected_output() {
    let out = ez_binary()
        .arg("Examples/basics.ez")
        .output()
        .expect("run ez binary");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Welcome to EzScript v0.2"), "got: {}", stdout);
}

#[test]
fn binary_prints_rustc_style_errors_and_exits_nonzero() {
    let dir = std::env::temp_dir().join("ezscript_bin_err");
    std::fs::create_dir_all(&dir).expect("temp dir");
    let file = dir.join("broken.ez");
    std::fs::write(&file, "let x be 1\nprint(undefined_var)\n").expect("write");
    let out = ez_binary().arg(&file).output().expect("run ez binary");
    assert!(!out.status.success());
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("error[EZ002]"), "got: {}", stderr);
    assert!(stderr.contains("-->"), "got: {}", stderr);
    assert!(stderr.contains("= help:"), "got: {}", stderr);
    assert!(stderr.contains("due to 1 previous error"), "got: {}", stderr);
}

#[test]
fn binary_reports_several_errors_in_one_run() {
    let dir = std::env::temp_dir().join("ezscript_bin_err2");
    std::fs::create_dir_all(&dir).expect("temp dir");
    let file = dir.join("broken2.ez");
    std::fs::write(&file, "let x 5\nlet y be 1\nprint \"hi\"\n").expect("write");
    let out = ez_binary().arg(&file).output().expect("run ez binary");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("EZ006"), "got: {}", stderr);
    assert!(stderr.contains("EZ007"), "got: {}", stderr);
    assert!(stderr.contains("due to 2 previous errors"), "got: {}", stderr);
}

#[test]
fn binary_version_and_explain_and_errors() {
    let out = ez_binary().arg("--version").output().expect("version");
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("ez 1.0.0"));

    let out = ez_binary().arg("--explain").arg("EZ002").output().expect("explain");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("EZ002"), "got: {}", stdout);
    assert!(stdout.contains("Define it first"), "got: {}", stdout);

    let out = ez_binary().arg("--explain").arg("EZ999").output().expect("bad explain");
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("unknown error code"));

    let out = ez_binary().arg("--definitely-not-a-flag").output().expect("bad flag");
    assert_eq!(out.status.code(), Some(2));

    let out = ez_binary().arg("no-such-file.ez").output().expect("missing file");
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("not found"));
}

#[test]
fn binary_repl_reads_from_stdin() {
    use std::io::Write as _;
    let mut child = ez_binary()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn repl");
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(b"let x be 21\nprint(x * 2)\nexit\n")
        .expect("write to repl");
    let out = child.wait_with_output().expect("wait");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("EzScript 1.0.0"), "got: {}", stdout);
    assert!(stdout.contains("42"), "got: {}", stdout);
}

// --- value semantics sanity (library API) --------------------------------

#[test]
fn value_equality_and_truthiness() {
    assert_eq!(Value::Number(1.0), Value::Number(1.0));
    assert_ne!(Value::Str("a".into()), Value::Number(1.0));
    // 0, "", [] and {} are falsey, like Python
    assert!(!Value::Number(0.0).truthy());
    assert!(!Value::Str(String::new()).truthy());
    assert!(!Value::List(vec![]).truthy());
    assert!(!Value::Dict(vec![]).truthy());
    assert!(
        Value::Dict(vec![(Value::Str("a".into()), Value::Number(1.0))]).truthy()
    );
}

#[test]
fn binary_time_flag_reports_execution_time_on_stderr() {
    let out = ez_binary()
        .args(["--time", "Examples/basics.ez"])
        .output()
        .expect("run ez binary");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stdout.contains("Welcome to EzScript v0.2"), "got: {}", stdout);
    assert!(!stdout.contains("Time took to execute"), "timing must not go to stdout");
    assert!(stderr.contains("Time took to execute: "), "got: {}", stderr);
}

#[test]
fn binary_prints_no_timing_without_the_flag() {
    let out = ez_binary()
        .arg("Examples/basics.ez")
        .output()
        .expect("run ez binary");
    assert!(!String::from_utf8_lossy(&out.stderr).contains("Time took to execute"));
}

#[test]
fn augmented_assignment_fast_path_matches_general_path() {
    let out = run(
        "let x be 0\nloop 5 times:\n    x += 2\nx -= 1\nx *= 3\nprint(x)\n\
         let s be \"a\"\ns += \"b\"\nprint(s)\n\
         let xs be [1]\nxs += [2]\nprint(xs)\n",
    );
    assert_eq!(out, "27\nab\n[1, 2]\n");
}

#[test]
fn augmented_assignment_updates_outer_variable_from_function_and_loop() {
    let out = run(
        "let total be 0\nfunction add(n):\n    total += n\nadd(4)\nadd(6)\n\
         for each i in [1, 2, 3]:\n    total += i\nprint(total)\n",
    );
    assert_eq!(out, "16\n");
}

#[test]
fn augmented_assignment_on_undefined_variable_still_errors() {
    let e = run_err("x += 1");
    assert_eq!(e.code, diagnostics::code::UNDEFINED_VARIABLE);
}

#[test]
fn loop_index_still_counts_from_zero_each_iteration() {
    let out = run("loop 3 times:\n    print(loop_index)\n");
    assert_eq!(out, "0\n1\n2\n");
}
