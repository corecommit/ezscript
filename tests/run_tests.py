"""EzScript interpreter test suite.

Run from the repo root:

    python tests/run_tests.py

Each test runs a small EzScript snippet through the interpreter and
checks its captured stdout, so a regression in any statement or
expression shows up as a failing test with the actual/expected output.
"""

import io
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stdout

TESTS_DIR = os.path.dirname(os.path.abspath(__file__))
REPO_ROOT = os.path.dirname(TESTS_DIR)
sys.path.insert(0, os.path.join(REPO_ROOT, "Interpreter"))

from ezscript_lang.errors import EzScriptError           # noqa: E402
from ezscript_lang.interpreter import run_source          # noqa: E402


def run(src, stdin=None):
    """Run EzScript source; return captured stdout."""
    buf = io.StringIO()
    old_stdin = sys.stdin
    if stdin is not None:
        sys.stdin = io.StringIO(stdin)
    try:
        with redirect_stdout(buf):
            run_source(src)
    finally:
        sys.stdin = old_stdin
    return buf.getvalue()


class VariablesAndPrintTests(unittest.TestCase):
    def test_let_and_print(self):
        self.assertEqual(run('let x be 5\nprint(x)'), "5\n")

    def test_multiple_values_in_print(self):
        self.assertEqual(run('let x be 1\nprint(x, "two", 3.5)'),
                         "1 two 3.5\n")

    def test_interpolation(self):
        self.assertEqual(run(
            'let name be "EzScript"\nprint("Hello {name}!")'),
            "Hello EzScript!\n")

    def test_interpolation_in_compound_expression(self):
        # Regression: "outer " + "{loop_index}" must interpolate like a
        # standalone literal would.
        self.assertEqual(run(
            'let x be 7\nprint("a" + "{x}" + "b")'), "a7b\n")

    def test_interpolation_of_expressions(self):
        # {name} placeholders now also evaluate expressions
        self.assertEqual(run(
            'let scores be [72, 88, 95]\n'
            'print("third: {scores[2]}, best: {max(scores)}, '
            'avg: {sum(scores) / len(scores)}")'),
            "third: 95, best: 95, avg: 85.0\n")

    def test_interpolation_undefined_stays_literal(self):
        self.assertEqual(run('print("{undefined_name}")'),
                         "{undefined_name}\n")

    def test_interpolation_value_with_quotes_is_safe(self):
        # A value containing quotes must not break the expression.
        self.assertEqual(run(
            'let name be \'say "hi"\'\nprint("He said {name}")'),
            'He said say "hi"\n')

    def test_bool_literals(self):
        self.assertEqual(run("print(true, false)"), "True False\n")

    def test_string_concat_of_two_literals(self):
        # Regression (original printed: cat" + "dog)
        self.assertEqual(run('print("cat" + "dog")'), "catdog\n")

    def test_natural_language_words_stay_in_strings(self):
        # Regression (original printed: Sam == Sam)
        self.assertEqual(run(
            'let name be "Sam"\nprint(name + " is " + name)'),
            "Sam is Sam\n")

    def test_true_false_inside_strings(self):
        # Regression (original turned " is true" into " == True")
        self.assertEqual(run('print("the flag is true")'),
                         "the flag is true\n")

    def test_escapes(self):
        # Regression (original mangled \\n into backslash+newline)
        self.assertEqual(run('print("a\\tb|\\n|end")'), "a\tb|\n|end\n")
        self.assertEqual(run('print("back\\\\n")'), "back\\n\n")
        self.assertEqual(run('print("quote: \\"q\\"")'), 'quote: "q"\n')

    def test_unterminated_string_is_an_error(self):
        with self.assertRaises(EzScriptError):
            run('let s be "never closed\nprint(s)')

    def test_inline_comments(self):
        self.assertEqual(
            run('let x be 5 # set x\nprint(x) # show # not a comment end'),
            "5\n")

    def test_inline_comment_marker_inside_string(self):
        self.assertEqual(run('print("a # b")'), "a # b\n")


class OperatorTests(unittest.TestCase):
    def test_natural_language_operators(self):
        self.assertEqual(run(
            'let a be 5\nlet b be 3\n'
            'print(a greater than b, a less than b, a is equal to 5, '
            'a not equal to b, a greater or equal to 5, a lesser or equal to 4)'),
            "True False True True True False\n")

    def test_is_not(self):
        self.assertEqual(run('let a be 1\nlet b be 2\nprint(a is not b)'),
                         "True\n")

    def test_arithmetic(self):
        self.assertEqual(run(
            "print(2 + 3 * 4, (2 + 3) * 4, 10 / 4, 10 // 4, 10 % 4, 2 ** 10)"),
            "14 20 2.5 2 2 1024\n")

    def test_division_by_zero(self):
        with self.assertRaises(EzScriptError) as ctx:
            run("let x be 1 / 0")
        self.assertIn("divide by zero", ctx.exception.message)


class AugmentedAssignmentTests(unittest.TestCase):
    def test_all_operators(self):
        self.assertEqual(run("let x be 2\nx += 3\nx *= 4\nx -= 2\nx //= 3\n"
                             "x %= 4\nprint(x)"), "2\n")

    def test_power_assign(self):
        # Regression (original: Variable 'x *' is not defined)
        self.assertEqual(run("let x be 2\nx **= 3\nprint(x)"), "8\n")

    def test_floor_divide_assign(self):
        self.assertEqual(run("let x be 7\nx //= 2\nprint(x)"), "3\n")

    def test_operator_inside_string_is_not_an_assignment(self):
        # Regression (original: Variable 'print("a' is not defined)
        self.assertEqual(run('print("a+=b")'), "a+=b\n")

    def test_augmented_undefined_variable(self):
        with self.assertRaises(EzScriptError) as ctx:
            run("x += 1")
        self.assertIn("'x' is not defined", ctx.exception.message)


class ControlFlowTests(unittest.TestCase):
    def test_if_else(self):
        src = 'let x be 1\nif x greater than 5:\n    print("big")\n' \
              'else:\n    print("small")\n'
        self.assertEqual(run(src), "small\n")

    def test_if_then_syntax(self):
        src = 'let x be 10\nif x greater than 5 then\n    print("big")\n'
        self.assertEqual(run(src), "big\n")

    def test_elif_chain(self):
        src = ('let x be 2\n'
               'if x greater than 5:\n    print("a")\n'
               'elif x greater than 1:\n    print("b")\n'
               'else:\n    print("c")\n')
        self.assertEqual(run(src), "b\n")

    def test_comment_between_if_and_else(self):
        src = ('let x be 1\n'
               'if x greater than 5:\n    print("big")\n'
               '# a comment in between\n'
               'else:\n    print("small")\n')
        self.assertEqual(run(src), "small\n")

    def test_loop_times(self):
        self.assertEqual(run(
            'loop 3 times:\n    print("hi {loop_index}")'),
            "hi 0\nhi 1\nhi 2\n")

    def test_loop_index_nested(self):
        # Regression (original left the inner loop's last index behind:
        # "after ... : 2")
        src = ('loop 2 times:\n'
               '    loop 3 times:\n        let y be 1\n'
               '    print("outer is {loop_index}")\n')
        self.assertEqual(run(src), "outer is 0\nouter is 1\n")

    def test_loop_index_restored_after_loop(self):
        src = 'loop 2 times:\n    print("in")\nprint("{loop_index}")\n'
        # After the loop the placeholder is gone (loop_index is scoped
        # to the loop).
        self.assertEqual(run(src), "in\nin\n{loop_index}\n")

    def test_while(self):
        src = ('let counter be 3\n'
               'while counter greater than 0:\n'
               '    print(counter)\n'
               '    let counter be counter - 1\n')
        self.assertEqual(run(src), "3\n2\n1\n")

    def test_for_each(self):
        src = 'for each item in [10, 20, 30]:\n    print(item)\n'
        self.assertEqual(run(src), "10\n20\n30\n")

    def test_for_each_over_string(self):
        src = 'for each ch in "ab":\n    print(ch)\n'
        self.assertEqual(run(src), "a\nb\n")

    def test_for_each_with_range(self):
        src = 'for each i in range(3):\n    print(i)\n'
        self.assertEqual(run(src), "0\n1\n2\n")

    def test_break_and_continue(self):
        src = ('loop 5 times:\n'
               '    if loop_index is equal to 1:\n        continue\n'
               '    if loop_index is equal to 3:\n        break\n'
               '    print(loop_index)\n')
        self.assertEqual(run(src), "0\n2\n")

    def test_break_outside_loop_is_error(self):
        with self.assertRaises(EzScriptError):
            run('print("x")\nbreak')

    def test_continue_outside_loop_is_error(self):
        with self.assertRaises(EzScriptError):
            run('print("x")\ncontinue')


class FunctionTests(unittest.TestCase):
    def test_function_with_return(self):
        src = ('function double(x):\n    return x * 2\n'
               'print(double(21))\n')
        self.assertEqual(run(src), "42\n")

    def test_function_default_parameter(self):
        src = ('function greet(name, greeting = "Hello"):\n'
               '    return greeting + ", " + name\n'
               'print(greet("Ez"))\n'
               'print(greet("Ez", "Hi"))\n')
        self.assertEqual(run(src), "Hello, Ez\nHi, Ez\n")

    def test_function_without_return(self):
        src = ('function shout(word):\n    print(word + "!")\n'
               'shout("go")\n')
        self.assertEqual(run(src), "go!\n")

    def test_recursion(self):
        src = ('function fact(n):\n'
               '    if n <= 1:\n        return 1\n'
               '    return n * fact(n - 1)\n'
               'print(fact(6))\n')
        self.assertEqual(run(src), "720\n")

    def test_multiple_return_values(self):
        src = ('function two():\n    return 1, 2\n'
               'let a, b be two()\nprint(a + b)\n')
        self.assertEqual(run(src), "3\n")

    def test_return_string_with_comma(self):
        # A comma inside the returned string must not wrap it in a tuple.
        src = ('function msg():\n    return "yes, no"\n'
               'let s be msg()\nprint(s)\n')
        self.assertEqual(run(src), "yes, no\n")

    def test_missing_parameter_is_error(self):
        src = 'function f(a, b):\n    return a + b\nprint(f(1))\n'
        with self.assertRaises(EzScriptError) as ctx:
            run(src)
        self.assertIn("Missing required parameter", ctx.exception.message)

    def test_top_level_return_ends_program(self):
        self.assertEqual(run('print("a")\nreturn\nprint("never")'), "a\n")


class ErrorHandlingTests(unittest.TestCase):
    def test_throw_and_catch(self):
        src = ('try:\n    throw "boom"\ncatch e:\n    print("caught: " + e)\n')
        self.assertEqual(run(src), "caught: boom\n")

    def test_catch_without_variable(self):
        src = ('try:\n    throw "boom"\ncatch:\n    print("caught")\n')
        self.assertEqual(run(src), "caught\n")

    def test_catch_runtime_error(self):
        src = ('try:\n    let x be 1 / 0\ncatch e:\n    print(e)\n')
        self.assertTrue(run(src).startswith("Cannot divide by zero"))

    def test_try_without_catch_is_error(self):
        with self.assertRaises(EzScriptError):
            run('try:\n    print("x")\nprint("after")')

    def test_globals_restored_after_caught_function_error(self):
        # A function that raises must not leave its parameters behind in
        # the global variables (regression: caught errors used to leave
        # the function's bindings behind).
        src = ('function risky(a):\n    throw "nope"\n'
               'let a be "outer"\n'
               'try:\n    risky(99)\ncatch e:\n    print("caught")\n'
               'print(a)\n')
        self.assertEqual(run(src), "caught\nouter\n")


class DataStructureTests(unittest.TestCase):
    def test_list_literal_and_index(self):
        self.assertEqual(run(
            'let xs be [1, 2, 3]\nprint(xs[0], xs[1 + 1])'), "1 3\n")

    def test_list_literal_with_brace_in_string(self):
        # Regression (original swallowed the next line and crashed)
        self.assertEqual(run(
            'let xs be ["a{b", 2]\nprint(xs[0], xs[1])'), "a{b 2\n")

    def test_multiline_list_literal(self):
        src = ('let grid be [\n    [1, 2],\n    [3, 4]\n]\n'
               'print(grid[1][0])\n')
        self.assertEqual(run(src), "3\n")

    def test_dict_literal(self):
        self.assertEqual(run(
            'let d be {"a": 1, "b": 2}\nprint(d["a"], d["b"])'), "1 2\n")

    def test_dict_with_colon_in_key(self):
        self.assertEqual(run(
            'let d be {"a:b": 1}\nprint(d["a:b"])'), "1\n")

    def test_dict_is_not_confused_with_comparison(self):
        # {a: 1} == {a: 1} is a comparison, not one big dict literal.
        self.assertEqual(
            run('let d be {"a": 1}\nprint(d is equal to {"a": 1})'),
            "True\n")

    def test_nested_containers(self):
        self.assertEqual(run(
            'let d be {"xs": [1, [2, 3]]}\nprint(d["xs"][1][0])'), "2\n")

    def test_builtin_functions(self):
        self.assertEqual(run(
            'print(len("abcd"), str(12) + "x", abs(-3), max(1, 9, 4))'),
            "4 12x 3 9\n")


class FileIOTests(unittest.TestCase):
    def test_write_read_append(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "out.txt").replace("\\", "/")
            src = (f'write "one" to file "{path}"\n'
                   f'append " two" to file "{path}"\n'
                   f'let content be read file "{path}"\n'
                   'print(content)\n')
            self.assertEqual(run(src), "one two\n")

    def test_read_missing_file(self):
        with self.assertRaises(EzScriptError) as ctx:
            run('let c be read file "/nonexistent/nope.ez"')
        self.assertIn("File not found", ctx.exception.message)

    def test_write_missing_keyword(self):
        with self.assertRaises(EzScriptError):
            run('write "x" to file "/nonexistent/x.txt"')

    def test_content_with_to_file_inside_string(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "out.txt").replace("\\", "/")
            src = (f'write "I wrote this to file {path} once" '
                   f'to file "{path}"\n'
                   f'let c be read file "{path}"\nprint(c)\n')
            self.assertEqual(run(src),
                             f"I wrote this to file {path} once\n")


class InputTests(unittest.TestCase):
    def test_let_input(self):
        self.assertEqual(run('let name be input("Name? ")\nprint(name)\n',
                             stdin="Ez\n"), "Name? Ez\n")


class LineNumberTests(unittest.TestCase):
    def test_undefined_variable_line_number(self):
        src = 'let x be 1\nlet y be 2\nprint(undefined_var)\n'
        with self.assertRaises(EzScriptError) as ctx:
            run(src)
        self.assertEqual(ctx.exception.line_number, 3)

    def test_if_condition_line_number(self):
        src = 'let x be 1\nif nosuch > 0:\n    print("never")\n'
        with self.assertRaises(EzScriptError) as ctx:
            run(src)
        self.assertEqual(ctx.exception.line_number, 2)

    def test_while_condition_line_number(self):
        src = 'let x be 1\nwhile nosuch > 0:\n    print("never")\n'
        with self.assertRaises(EzScriptError) as ctx:
            run(src)
        self.assertEqual(ctx.exception.line_number, 2)

    def test_print_without_parentheses_is_error(self):
        with self.assertRaises(EzScriptError) as ctx:
            run('print "hi"')
        self.assertIn("parentheses", ctx.exception.message)


class ExamplesTests(unittest.TestCase):
    def test_basics_example(self):
        with open(os.path.join(REPO_ROOT, "Examples", "basics.ez")) as f:
            src = f.read()
        expected = ("Welcome to EzScript v0.2\n"
                    "You are using the beta version\n"
                    "Loop index is 0\nLoop index is 1\nLoop index is 2\n"
                    "Loop index is 3\nLoop index is 4\n"
                    "3\n2\n1\nDone!\n")
        self.assertEqual(run(src), expected)

    def test_other_examples(self):
        examples_dir = os.path.join(REPO_ROOT, "Examples")
        examples = [name for name in os.listdir(examples_dir)
                    if name.endswith(".ez") and name != "basics.ez"]
        # Examples that create files (files.ez) run in a temp directory
        # so they never litter the repo.
        original_cwd = os.getcwd()
        tmp = tempfile.TemporaryDirectory()
        try:
            os.chdir(tmp.name)
            for name in examples:
                with open(os.path.join(examples_dir, name)) as f:
                    src = f.read()
                if "showWindow" in src:   # graphics examples need a display
                    continue
                with self.subTest(example=name):
                    run(src)  # must run without raising
        finally:
            os.chdir(original_cwd)
            tmp.cleanup()


class GraphicsTests(unittest.TestCase):
    def test_draw_without_window_is_clear_error(self):
        with self.assertRaises(EzScriptError) as ctx:
            run('drawCircle(10, 10, 5, "black")')
        self.assertIn("createWindow", ctx.exception.message)


if __name__ == "__main__":
    unittest.main(verbosity=2)
