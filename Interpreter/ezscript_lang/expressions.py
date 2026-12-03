"""Expression evaluation.

EzScript expressions are evaluated by translating the natural-language
operators (``greater than``, ``is equal to``, ...) to their symbolic
form — outside string literals — and letting Python's expression engine
do the arithmetic, with the EzScript variables, functions and builtins
in scope. Owning the whole pipeline in a real lexer/parser is the goal
of the native rewrite (see docs/ROADMAP.md); this module is the
compatibility layer.
"""

import re

from .errors import EzScriptError
from . import textutils
from .builtins import BUILTINS
from .graphics import GRAPHICS_BUILTINS

# Global program state, shared with interpreter.py (same dict objects).
variables = {}
functions = {}

ALL_BUILTINS = {**BUILTINS, **GRAPHICS_BUILTINS}

# {name} placeholders; the content never contains braces itself.
_PLACEHOLDER_RE = re.compile(r'\{([^{}]+)\}')

# Natural-language operators, longest match first (the scanner checks
# patterns in order at every position).
_NL_OPERATORS = [
    (" is equal to ", " == "),
    (" greater or equal to ", " >= "),
    (" lesser or equal to ", " <= "),
    (" greater than ", " > "),
    (" less than ", " < "),
    (" not equal to ", " != "),
    (" is not ", " != "),
    (" is ", " == "),
]


def _translate_operators(expr):
    """Rewrite natural-language comparisons to symbolic ones, leaving
    string contents alone."""
    expr = textutils.replace_outside_strings(expr, _NL_OPERATORS)
    expr = textutils.replace_outside_strings(
        expr, [(" true", " True"), (" false", " False")])
    if expr == "true":
        return "True"
    if expr == "false":
        return "False"
    return expr


def _eval_dict_literal(expr, line_num):
    """Evaluate a ``{key: value, ...}`` dictionary literal."""
    dict_content = expr[1:-1].strip()
    if not dict_content:
        return {}

    result_dict = {}
    for part in textutils.split_top_level_commas(dict_content):
        colon = textutils.find_outside_strings(part, ":")
        if colon == -1:
            raise EzScriptError(f"Invalid dictionary item: {part}", line_num)
        key = eval_expr(part[:colon].strip(), line_num)
        value = eval_expr(part[colon + 1:].strip(), line_num)
        result_dict[key] = value
    return result_dict


def interpolate(text):
    """Interpolate ``{name}`` placeholders with variable values.

    A placeholder whose content is not a defined variable is evaluated
    as an expression (``"{scores[2]}"``, ``"{len(items)}"``); when that
    also fails — like an undefined name or JSON-looking text — the
    placeholder stays literal, exactly like the original interpreter.
    """

    def subst(match):
        name = match.group(1)
        if name in variables:
            return str(variables[name])
        try:
            return str(eval_expr(name))
        except EzScriptError:
            return match.group(0)

    return _PLACEHOLDER_RE.sub(subst, text)


def _interpolate_string_literals(expr):
    """Interpolate ``{name}`` placeholders inside every string literal of
    a compound expression (``"a" + "{x}"``).

    Each literal is evaluated to its final value and re-encoded with
    ``repr`` before the expression is handed to the evaluator, so a
    variable value containing quotes or braces can never break the
    surrounding expression.
    """
    out = []
    i = 0
    n = len(expr)
    while i < n:
        ch = expr[i]
        if ch in ('"', "'"):
            end = textutils.scan_string(expr, i)
            if end is None:
                out.append(expr[i:])
                break
            value = textutils.unescape(expr[i + 1:end - 1])
            if '{' in value and '}' in value:
                value = interpolate(value)
            out.append(repr(value))
            i = end
            continue
        out.append(ch)
        i += 1
    return ''.join(out)


def eval_expr(expr, line_num=None):
    """Evaluate an expression using current variables and built-in functions."""
    expr = expr.strip()

    # Whole-expression numbers
    try:
        return int(expr)
    except ValueError:
        pass
    try:
        return float(expr)
    except ValueError:
        pass

    # String literal, only when the *whole* expression is exactly one
    # string ("a" + "b" must NOT be treated as a single literal).
    parsed = textutils.parse_string_literal(expr)
    if parsed is not None:
        raw, rest = parsed
        if not rest.strip():
            value = textutils.unescape(raw)
            if '{' in value and '}' in value:
                value = interpolate(value)
            return value
        # Starts with a string but continues after it ("a" + "b"):
        # fall through to the full expression engine below.

    # Dictionary literals {key: value, ...}
    if textutils.is_single_braced(expr):
        return _eval_dict_literal(expr, line_num)

    # Interpolate {name} inside every string literal of a compound
    # expression, then translate natural-language operators.
    expr = _interpolate_string_literals(expr)
    expr = _translate_operators(expr)

    try:
        # Combine variables, functions and built-ins for evaluation
        context = {**ALL_BUILTINS, **variables, **functions}
        return eval(expr, {"__builtins__": {}}, context)
    except NameError as e:
        var_name = str(e).split("'")[1] if "'" in str(e) else "unknown"
        raise EzScriptError(f"Variable '{var_name}' is not defined", line_num)
    except ZeroDivisionError:
        raise EzScriptError("Cannot divide by zero", line_num)
    except IndexError as e:
        raise EzScriptError(f"List index out of range: {e}", line_num)
    except KeyError as e:
        raise EzScriptError(f"Dictionary key not found: {e}", line_num)
    except TypeError as e:
        raise EzScriptError(f"Type error: {e}", line_num)
    except SyntaxError as e:
        raise EzScriptError(f"Syntax error in expression: {e}", line_num)
    except EzScriptError:
        # Re-raise EzScriptError without wrapping it
        raise
    except Exception as e:
        raise EzScriptError(f"Invalid expression: {e}", line_num)
