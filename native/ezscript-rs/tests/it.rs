//! Integration tests for the native EzScript interpreter.

use std::io::Write;
use std::path::PathBuf;

use ezscript_rs::ast::EzErr;
use ezscript_rs::Interp;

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

#[test]
fn let_print_and_interpolation() {
    assert_eq!(run("let x be 5\nprint(x)"), "5\n");
    assert_eq!(run("let name be \"Ez\"\nprint(\"hi {name}!\")"), "hi Ez!\n");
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
    let out = run("let name be \"Sam\"\nprint(name + \" is \" + name)");
    assert_eq!(out, "Sam is Sam\n");
    assert_eq!(run("print(\"the flag is true\")"), "the flag is true\n");
}

#[test]
fn natural_language_comparisons() {
    let src = "let a be 5\nlet b be 3\nprint(a greater than b, \
               a less than b, a is equal to 5, a not equal to b, \
               a greater or equal to 5, a lesser or equal to 4, \
               a is not b, a is b)";
    assert_eq!(run(src),
               "True False True True True False True False\n");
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
fn augmented_assignment_all_operators() {
    assert_eq!(
        run("let x be 2\nx += 3\nx *= 4\nx -= 2\nx //= 3\nx %= 4\nx **= 3\nprint(x)"),
        "8\n",
    );
}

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
    assert_eq!(run("loop 3 times:\n    print(\"hi {loop_index}\")"),
               "hi 0\nhi 1\nhi 2\n");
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
fn break_outside_loop_is_a_parse_error() {
    let e = run_err("print(\"x\")\nbreak");
    assert!(e.message.contains("break"), "got: {}", e.message);
}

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
    assert!(e.message.contains("Missing required parameter: b"),
            "got: {}", e.message);
}

#[test]
fn infinite_recursion_is_caught() {
    let e = run_err("function f(x):\n    return f(x)\nf(1)");
    assert!(e.message.contains("maximum call depth"), "got: {}", e.message);
}

#[test]
fn throw_and_try_catch() {
    let out = run(
        "try:\n    throw \"boom\"\ncatch e:\n    print(\"caught: \" + e)\n",
    );
    assert_eq!(out, "caught: boom\n");
}

#[test]
fn catch_catches_runtime_errors() {
    let out = run("try:\n    let x be 1 / 0\ncatch e:\n    print(e)\n");
    assert_eq!(out, "Cannot divide by zero\n");
}

#[test]
fn try_without_catch_is_an_error() {
    let e = run_err("try:\n    print(\"x\")\nprint(\"after\")");
    assert!(e.message.contains("catch"), "got: {}", e.message);
}

#[test]
fn lists_and_indexing() {
    assert_eq!(run("let xs be [1, 2, 3]\nprint(xs[0], xs[2], xs[-1])"),
               "1 3 3\n");
    assert_eq!(run("print([1, 2] + [3])"), "[1, 2, 3]\n");
}

#[test]
fn undefined_variable_reports_line() {
    let e = run_err("let x be 1\nlet y be 2\nprint(nope)");
    assert_eq!(e.line, 3);
    assert!(e.message.contains("'nope'"), "got: {}", e.message);
}

#[test]
fn unknown_statement_is_an_error() {
    let e = run_err("frobnicate 1 2 3");
    assert!(e.message.contains("frobnicate") || e.message.contains("unexpected"),
            "got: {}", e.message);
}

#[test]
fn dictionaries_give_a_clear_error() {
    let e = run_err("let d be {\"a\": 1}");
    assert!(e.message.contains("dictionaries"), "got: {}", e.message);
}

#[test]
fn print_without_parentheses_is_an_error() {
    let e = run_err("print \"hi\"");
    assert!(e.message.contains("parentheses"), "got: {}", e.message);
}

#[test]
fn write_read_append_files() {
    let dir = std::env::temp_dir();
    let path = dir.join("ezscript_rs_test_notes.txt");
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
fn wait_zero_seconds_runs() {
    assert_eq!(run("wait 0 seconds\nprint(\"done\")"), "done\n");
}

#[test]
fn basics_example_end_to_end() {
    // The same file the Python interpreter runs, with identical output.
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../Examples/basics.ez");
    let src = std::fs::read_to_string(&root)
        .expect("Examples/basics.ez exists");
    let expected = "Welcome to EzScript v0.2\n\
                    You are using the beta version\n\
                    Loop index is 0\nLoop index is 1\nLoop index is 2\n\
                    Loop index is 3\nLoop index is 4\n\
                    3\n2\n1\nDone!\n";
    assert_eq!(run(&src), expected);
}

#[test]
fn strings_and_functions_examples_end_to_end() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../Examples");
    for name in ["strings.ez", "functions.ez"] {
        let src = std::fs::read_to_string(root.join(name))
            .expect("example exists");
        let out = run(&src);
        assert!(!out.is_empty(), "{} printed nothing", name);
        let _ = std::io::stdout().write_all(out.as_bytes());
    }
}

#[test]
fn logical_and_or_not_short_circuit() {
    assert_eq!(run("print(true and false, true or false, not true)"),
               "False True False\n");
    // `and` skips the right side when the left is falsy,
    // `or` skips it when the left is truthy.
    assert_eq!(run("print(false and 1 / 0)"), "False\n");
    assert_eq!(run("print(true or 1 / 0)"), "True\n");
}
