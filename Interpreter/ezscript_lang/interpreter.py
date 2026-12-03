"""Statement execution: the heart of the EzScript interpreter.

Each statement family (function, if, loop, while, for each, try, ...)
lives in its own ``_do_*`` handler. ``run_block`` only handles blank
lines, comments, indentation and error wrapping, then dispatches to the
handlers — the original 600-line ``run_block`` if/elif chain was the
main reason the old single file was so hard to work on.

Execution is still line-based (indentation blocks), like the original
interpreter; the native rewrite in native/ replaces this with a real
lexer/parser (see docs/ROADMAP.md).
"""

import re
import sys
import time

from .errors import EzScriptError, Return, Break, Continue
from . import textutils
from .expressions import eval_expr, variables, functions

# `x **= 3` must bind as **= (not *= with a broken target), so longer
# operators are listed before their prefixes.
_AUGMENTED_OPS = ['**=', '//=', '+=', '-=', '*=', '/=', '%=']
_AUGMENTED_RE = re.compile(
    r'^([A-Za-z_][A-Za-z0-9_]*)\s*(\*\*=|//=|\+=|-=|\*=|/=|%=)(.*)$', re.DOTALL)

# One indentation level deeper than a block header. Using +1 (any deeper
# indent) instead of the old +4 keeps 1/2/3-space indented bodies
# working; the block-end scan below already accepted any deeper indent,
# so the two no longer disagree on what belongs to a block.


# --- line helpers --------------------------------------------------------

def _line_indent(line):
    return len(line) - len(line.lstrip())


def _next_code_line(lines, i):
    """Index of the first non-blank, non-comment line at or after i."""
    j = i
    while j < len(lines):
        if lines[j].strip() and not textutils.is_comment(lines[j]):
            return j
        j += 1
    return len(lines)


def _block_end(lines, start, parent_indent):
    """Index just past the indented block that starts at ``start``.

    Blank lines, comments and anything more indented than
    ``parent_indent`` belong to the block.
    """
    end = start
    while end < len(lines):
        line = lines[end]
        if not line.strip() or textutils.is_comment(line):
            end += 1
            continue
        if _line_indent(line) <= parent_indent:
            break
        end += 1
    return end


def _header_condition(s, keyword):
    """Condition text of an `if/elif/while <cond>:` (or `... then`) header."""
    body = s[len(keyword) + 1:]
    if body.endswith(" then"):
        return body[:-5].strip()
    return body[:-1].strip()


def _has_augmented_operator(s):
    """True when an augmented-assignment operator appears outside
    string literals (so ``print("a+=b")`` is not mistaken for one)."""
    return any(textutils.find_outside_strings(s, op) != -1
               for op in _AUGMENTED_OPS)


# --- statement handlers --------------------------------------------------

def _do_function(lines, i, s, current_indent):
    """`function name(a, b = 1):` definition."""
    func_sig = s[len("function "):].strip()
    if func_sig.endswith(":"):
        func_sig = func_sig[:-1]

    paren_idx = func_sig.index("(")
    name = func_sig[:paren_idx].strip()
    params_str = func_sig[paren_idx + 1:func_sig.rindex(")")]

    params = []
    defaults = {}
    if params_str.strip():
        for param in params_str.split(","):
            param = param.strip()
            if "=" in param:
                param_name, default_val = param.split("=", 1)
                param_name = param_name.strip()
                defaults[param_name] = eval_expr(default_val.strip(), i + 1)
                params.append(param_name)
            else:
                params.append(param)

    body_start = i + 1
    body_end = _block_end(lines, body_start, current_indent)
    functions[name] = _make_function(lines, body_start, body_end, params,
                                     defaults, current_indent)
    return body_end


def _make_function(lines, body_start, body_end, params, defaults,
                   func_indent):
    """Build the Python callable registered for an EzScript function.

    Calling conventions match the original interpreter: parameters are
    bound in the global variable table, the previous globals are
    restored afterwards (so locals vanish when the call ends, even when
    the body raises an error caught by an EzScript `try`), and `return`
    unwinds through the Return exception.
    """
    def fn(*args, **kwargs):
        backup = variables.copy()

        # Handle positional arguments
        for p, a in zip(params, args):
            variables[p] = a

        # Handle remaining parameters with defaults
        for idx in range(len(args), len(params)):
            param = params[idx]
            if param in kwargs:
                variables[param] = kwargs[param]
            elif param in defaults:
                variables[param] = defaults[param]
            else:
                raise EzScriptError(f"Missing required parameter: {param}")

        try:
            try:
                run_block(lines, body_start, func_indent + 1)
                result = None
            except Return as r:
                result = r.value
        finally:
            variables.clear()
            variables.update(backup)
        return result

    return fn


def _do_return(s, i):
    """`return expr` / `return a, b` / `return`."""
    expr = s[len("return "):].strip()
    if textutils.find_outside_strings(expr, ",") != -1:
        parts = textutils.split_top_level_commas(expr)
        if len(parts) > 1:
            raise Return(tuple(eval_expr(part, i + 1) for part in parts))
        # A single value that merely contains a comma inside a string
        # is returned as-is, not wrapped in a 1-element tuple.
        raise Return(eval_expr(parts[0], i + 1))
    if expr:
        raise Return(eval_expr(expr, i + 1))
    raise Return(None)


def _do_read_file(s, i):
    """`let <var> be read file <path>`."""
    marker = " be read file "
    idx = textutils.find_outside_strings(s, marker)
    var_name = s[4:idx].strip()
    file_path = eval_expr(s[idx + len(marker):].strip(), i + 1)
    try:
        with open(file_path, 'r') as f:
            variables[var_name] = f.read()
    except FileNotFoundError:
        raise EzScriptError(f"File not found: '{file_path}'", i + 1)
    except Exception as e:
        raise EzScriptError(f"Cannot read file '{file_path}': {e}", i + 1)


def _do_let(lines, i, s, current_indent):
    """`let x be <expr>`, `let a, b be <expr>`, and multi-line list/dict
    literals."""
    marker = " be "
    idx = textutils.find_outside_strings(s, marker)
    if idx == -1:
        raise EzScriptError(
            "let statement is missing 'be' — use: let <name> be <value>",
            i + 1)
    vars_part = s[4:idx].strip()
    expr_part = s[idx + len(marker):].strip()

    if "," in vars_part:
        # Multiple variables: unpack when the value is a matching
        # list/tuple, otherwise assign the same value to all of them.
        var_names = [v.strip() for v in vars_part.split(",")]
        value = eval_expr(expr_part, i + 1)
        if isinstance(value, (list, tuple)) and len(value) == len(var_names):
            for var, val in zip(var_names, value):
                variables[var] = val
        else:
            for var in var_names:
                variables[var] = value
        return i + 1

    # Single variable. A value that starts with `[` or `{` may span
    # several lines until its brackets balance (brackets inside string
    # literals do not count).
    expr = expr_part
    j = i
    if expr.startswith("{") or expr.startswith("["):
        while textutils.net_bracket_depth(expr) > 0 and j + 1 < len(lines):
            j += 1
            expr += "\n" + lines[j].rstrip()
    variables[vars_part] = eval_expr(expr, j + 1)
    return j + 1


def _do_augmented(s, i):
    """`x += 1` and friends, including `**=` and `//=`."""
    m = _AUGMENTED_RE.match(s)
    if m is None:
        raise EzScriptError(
            "augmented assignment needs a plain variable name "
            "(x += 1); to change one item of a list, use "
            "`let items be <new list>`", i + 1)
    var, op, expr = m.group(1), m.group(2), m.group(3).strip()
    if var not in variables:
        raise EzScriptError(f"Variable '{var}' is not defined", i + 1)
    value = eval_expr(expr, i + 1)
    try:
        if op == '+=':
            variables[var] += value
        elif op == '-=':
            variables[var] -= value
        elif op == '*=':
            variables[var] *= value
        elif op == '//=':
            variables[var] //= value
        elif op == '/=':
            variables[var] /= value
        elif op == '%=':
            variables[var] %= value
        elif op == '**=':
            variables[var] **= value
    except TypeError as e:
        raise EzScriptError(f"Type error: {e}", i + 1)
    except ZeroDivisionError:
        raise EzScriptError("Cannot divide by zero", i + 1)


def _do_print(s, i):
    """`print(a, b, ...)`. Interpolation happens per argument when the
    argument is evaluated, so a value that merely *contains* braces is
    printed as-is."""
    if not s.endswith(")"):
        raise EzScriptError("Missing closing parenthesis in print statement",
                            i + 1)
    expr = s[s.index("(") + 1:-1].strip()
    parts = textutils.split_top_level_commas(expr)
    results = []
    for part in parts:
        results.append(str(eval_expr(part, i + 1)))
    print(" ".join(results))


def _do_wait(s, i):
    """`wait <expr> seconds` / `... second`."""
    time_expr = s[5:].replace("seconds", "").replace("second", "").strip()
    wait_time = float(eval_expr(time_expr, i + 1))
    time.sleep(wait_time)


def _do_write_file(s, i, mode):
    """`write <content> to file <path>` / `append ... to file ...`."""
    marker = " to file "
    idx = textutils.find_outside_strings(s, marker)
    verb_len = len("write ") if mode == 'w' else len("append ")
    content = str(eval_expr(s[verb_len:idx].strip(), i + 1))
    file_path = eval_expr(s[idx + len(marker):].strip(), i + 1)
    try:
        with open(file_path, mode) as f:
            f.write(content)
    except Exception as e:
        raise EzScriptError(f"Cannot {'write to' if mode == 'w' else 'append to'} "
                            f"file '{file_path}': {e}", i + 1)


def _do_if(lines, i, s, current_indent, loop_context):
    """`if <cond>:` block plus its `elif`/`else` chain."""
    condition = _header_condition(s, "if")
    body_start = i + 1
    body_end = _block_end(lines, body_start, current_indent)

    executed = False
    if eval_expr(condition, i + 1):
        run_block(lines, body_start, current_indent + 1, loop_context)
        executed = True

    # elif / else chain: blank lines and comments between branches
    # belong to the chain.
    i = body_end
    while True:
        j = _next_code_line(lines, i)
        if j >= len(lines):
            break
        line = lines[j].strip()
        if _line_indent(lines[j]) != current_indent:
            break
        if line.startswith("elif ") and (line.endswith(" then")
                                         or line.endswith(":")):
            condition = _header_condition(line, "elif")
            branch_start = j + 1
            branch_end = _block_end(lines, branch_start, current_indent)
            if not executed and eval_expr(condition, j + 1):
                run_block(lines, branch_start, current_indent + 1,
                          loop_context)
                executed = True
            i = branch_end
        elif line == "else" or line == "else:":
            branch_start = j + 1
            branch_end = _block_end(lines, branch_start, current_indent)
            if not executed:
                run_block(lines, branch_start, current_indent + 1,
                          loop_context)
            i = branch_end
            break
        else:
            break
    return i


def _do_loop(lines, i, s, current_indent):
    """`loop <count> times:` with `loop_index` set per iteration.

    The previous value of ``loop_index`` is restored when the loop
    ends, so a nested ``loop`` no longer clobbers the outer loop's
    index after the inner one finishes.
    """
    count_expr = s[len("loop "):-len(" times:")].strip()
    count = int(eval_expr(count_expr, i + 1))
    body_start = i + 1
    body_end = _block_end(lines, body_start, current_indent)

    had_index = 'loop_index' in variables
    old_index = variables.get('loop_index')
    try:
        for loop_idx in range(count):
            variables['loop_index'] = loop_idx
            try:
                run_block(lines, body_start, current_indent + 1,
                          loop_context=True)
            except Break:
                break
            except Continue:
                continue
    finally:
        if had_index:
            variables['loop_index'] = old_index
        else:
            variables.pop('loop_index', None)
    return body_end


def _do_while(lines, i, s, current_indent):
    """`while <cond>:` loop."""
    condition = _header_condition(s, "while")
    body_start = i + 1
    body_end = _block_end(lines, body_start, current_indent)

    while eval_expr(condition, i + 1):
        try:
            run_block(lines, body_start, current_indent + 1, loop_context=True)
        except Break:
            break
        except Continue:
            continue
    return body_end


def _do_for_each(lines, i, s, current_indent):
    """`for each <var> in <iterable>:` loop."""
    body = s[len("for each "):]
    if body.endswith(" then"):
        body = body[:-5]
    else:
        body = body[:-1]
    idx = textutils.find_outside_strings(body, " in ")
    var_name = body[:idx].strip()
    iterable = eval_expr(body[idx + len(" in "):].strip(), i + 1)

    body_start = i + 1
    body_end = _block_end(lines, body_start, current_indent)

    for item in iterable:
        variables[var_name] = item
        try:
            run_block(lines, body_start, current_indent + 1, loop_context=True)
        except Break:
            break
        except Continue:
            continue
    return body_end


def _do_try(lines, i, s, current_indent, loop_context):
    """`try:` / `catch <err>:` error handling."""
    try_start = i + 1
    try_end = _block_end(lines, try_start, current_indent)

    next_idx = _next_code_line(lines, try_end)
    if next_idx >= len(lines) \
            or not lines[next_idx].strip().startswith("catch"):
        raise EzScriptError("try block must have a catch block", i + 1)

    catch_line = lines[next_idx].strip()
    if catch_line == "catch:":
        error_var = None
    elif catch_line.startswith("catch ") and catch_line.endswith(":"):
        error_var = catch_line[len("catch "):-1].strip()
    else:
        raise EzScriptError("Invalid catch syntax", next_idx + 1)

    catch_start = next_idx + 1
    catch_end = _block_end(lines, catch_start, current_indent)

    try:
        run_block(lines, try_start, current_indent + 1, loop_context)
    except Exception as e:
        if isinstance(e, (Return, Break, Continue)):
            raise
        if error_var:
            variables[error_var] = str(e)
        run_block(lines, catch_start, current_indent + 1, loop_context)

    return catch_end


# --- dispatch ------------------------------------------------------------

def _run_statement(lines, i, s, current_indent, loop_context):
    """Execute one statement; returns the index of the next line.

    Statement order matches the original interpreter. Two dead
    branches from the original are gone: the `let ... be input(...)`
    special case (unreachable — the general `let` handled it first) and
    the `.`-method-call branch (also unreachable — the general call
    branch below already matched every such line).
    """

    # Function definition
    if s.startswith("function ") and ("(" in s and ")" in s):
        return _do_function(lines, i, s, current_indent)

    # RETURN
    if s.startswith("return "):
        _do_return(s, i)
        return i + 1
    if s == "return":
        raise Return(None)

    # BREAK / CONTINUE
    if s == "break":
        if not loop_context:
            raise EzScriptError("'break' can only be used inside a loop", i + 1)
        raise Break()
    if s == "continue":
        if not loop_context:
            raise EzScriptError("'continue' can only be used inside a loop",
                                i + 1)
        raise Continue()

    # THROW (raise an error)
    if s.startswith("throw "):
        raise EzScriptError(str(eval_expr(s[6:], i + 1)), i + 1)

    # READ FILE (must be checked before the general let assignment)
    if s.startswith("let ") and \
            textutils.find_outside_strings(s, " be read file ") != -1:
        _do_read_file(s, i)
        return i + 1

    # LET assignment (supports multiple variables and unpacking)
    if s.startswith("let "):
        return _do_let(lines, i, s, current_indent)

    # Augmented assignment (x += 1, x **= 2, ...)
    if _has_augmented_operator(s):
        _do_augmented(s, i)
        return i + 1

    if s.startswith("print ") and not s.startswith("print("):
        raise EzScriptError(
            "print requires parentheses: use print(...) instead of print ...",
            i + 1)

    # Print
    if s.startswith("print("):
        _do_print(s, i)
        return i + 1

    # Wait/Sleep
    if s.startswith("wait ") and ("second" in s or "seconds" in s):
        _do_wait(s, i)
        return i + 1

    # WRITE / APPEND FILE
    if s.startswith("write ") and \
            textutils.find_outside_strings(s, " to file ") != -1:
        _do_write_file(s, i, 'w')
        return i + 1
    if s.startswith("append ") and \
            textutils.find_outside_strings(s, " to file ") != -1:
        _do_write_file(s, i, 'a')
        return i + 1

    # IF / ELIF / ELSE
    if s.startswith("if ") and (s.endswith(" then") or s.endswith(":")):
        return _do_if(lines, i, s, current_indent, loop_context)

    # LOOP (repeat N times)
    if s.startswith("loop ") and s.endswith(" times:"):
        return _do_loop(lines, i, s, current_indent)

    # WHILE loop
    if s.startswith("while ") and (s.endswith(":") or s.endswith(" then")):
        return _do_while(lines, i, s, current_indent)

    # FOR EACH loop
    if s.startswith("for each ") and (s.endswith(":") or s.endswith(" then")) \
            and textutils.find_outside_strings(s, " in ") != -1:
        return _do_for_each(lines, i, s, current_indent)

    # TRY-CATCH error handling
    if s == "try:":
        return _do_try(lines, i, s, current_indent, loop_context)

    # Function call or other expression statement
    if "(" in s and ")" in s:
        eval_expr(s, i + 1)
        return i + 1

    # Anything else is silently ignored, exactly like the original
    # interpreter (documented in docs/IMPROVEMENTS.md as remaining
    # design debt; the native interpreter reports unknown statements).
    return i + 1


# --- block execution -----------------------------------------------------

def run_block(lines, start, indent, loop_context=False):
    """Execute a block of code with proper scope handling.

    Runs statements from ``start`` until the indentation drops below
    ``indent``; returns the index of the first line after the block.
    """
    i = start
    while i < len(lines):
        line = lines[i]

        # Skip empty lines and comments
        if not line.strip() or textutils.is_comment(line):
            i += 1
            continue

        # Strip inline comments
        line = textutils.strip_inline_comment(line)
        if not line.strip():
            i += 1
            continue

        current_indent = _line_indent(line)
        if current_indent < indent:
            return i

        s = line.strip()

        try:
            i = _run_statement(lines, i, s, current_indent, loop_context)
        except EzScriptError as e:
            if e.line_number is None:
                e.line_number = i + 1
            raise
        except (Return, Break, Continue):
            # Control flow must reach the enclosing function/loop, not
            # be converted into a runtime error.
            raise
        except Exception as e:
            raise EzScriptError(str(e), i + 1)

    return i


# --- entry points --------------------------------------------------------

def run_source(source):
    """Run EzScript source text.

    EzScriptError propagates to the caller (the test suite uses this);
    a top-level `return` simply stops the program, matching run_file.
    """
    variables.clear()
    functions.clear()
    lines = source.split("\n")
    try:
        run_block(lines, 0, 0)
    except Return:
        pass


def run_file(file):
    """Run an EzScript file."""
    if not file.endswith(".ez"):
        raise Exception("EzScript files must end with .ez")

    try:
        with open(file) as f:
            source = f.read()
    except FileNotFoundError:
        print(f"Error: File '{file}' not found", file=sys.stderr)
        sys.exit(1)

    try:
        run_source(source)
    except EzScriptError as e:
        lines = source.split("\n")
        print(f"\n{'='*60}", file=sys.stderr)
        print(f"EzScript Error on line {e.line_number}:", file=sys.stderr)
        print(f"{'='*60}", file=sys.stderr)
        if e.line_number and 0 < e.line_number <= len(lines):
            print(f"  {lines[e.line_number-1].strip()}", file=sys.stderr)
            print(f"  {'~' * len(lines[e.line_number-1].strip())}",
                  file=sys.stderr)
        print(f"\n{e.message}", file=sys.stderr)
        print(f"{'='*60}\n", file=sys.stderr)
        sys.exit(1)
    except Exception as e:
        print(f"\nUnexpected Error: {e}", file=sys.stderr)
        sys.exit(1)
