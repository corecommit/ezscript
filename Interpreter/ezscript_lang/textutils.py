"""Line- and string-level helpers shared by the interpreter.

Every rule about "is this character inside a string literal",
"split here but only outside strings" and "how do escapes work" lives in
this module so the whole interpreter uses exactly one implementation of
each rule. Before this module existed, several copies of ad-hoc string
scanning drifted apart and produced the bugs listed in
docs/IMPROVEMENTS.md (corrupted concatenation, `**=` misparses,
natural-language operators eating string contents, ...).
"""

from .config import COMMENT_STYLES

# Escape sequences recognised inside string literals. Unknown escapes
# (like ``\\d``) are kept verbatim, matching earlier interpreter versions.
_ESCAPES = {'n': '\n', 't': '\t', 'r': '\r', '\\': '\\', '"': '"', "'": "'"}


def is_comment(line):
    """Check if a line is a comment based on configured styles."""
    stripped = line.strip()
    return any(stripped.startswith(style) for style in COMMENT_STYLES)


def scan_string(text, i):
    """``text[i]`` must be a quote character.

    Return the index just past the matching closing quote, honouring
    backslash escapes (so ``"a\\\""`` ends at the real closing quote).
    Return ``None`` when the literal is never closed.
    """
    quote = text[i]
    i += 1
    n = len(text)
    while i < n:
        ch = text[i]
        if ch == '\\' and i + 1 < n:
            i += 2
            continue
        if ch == quote:
            return i + 1
        i += 1
    return None


def strip_inline_comment(line):
    """Remove an inline comment, ignoring comment markers inside strings."""
    result = []
    i = 0
    n = len(line)
    while i < n:
        ch = line[i]
        if ch in ('"', "'"):
            end = scan_string(line, i)
            if end is None:
                # Unterminated string: keep the rest of the line as-is.
                result.append(line[i:])
                break
            result.append(line[i:end])
            i = end
            continue
        if any(line.startswith(style, i) for style in COMMENT_STYLES):
            return ''.join(result).rstrip()
        result.append(ch)
        i += 1
    return ''.join(result).rstrip()


def unescape(s):
    """Process backslash escapes in string content in a single pass.

    Doing this with chained ``str.replace`` calls (as earlier versions
    did) processes the *output* of earlier replacements again, so
    ``backslash backslash n`` became ``backslash + newline`` instead of
    the literal two characters.
    """
    out = []
    i = 0
    n = len(s)
    while i < n:
        ch = s[i]
        if ch == '\\' and i + 1 < n and s[i + 1] in _ESCAPES:
            out.append(_ESCAPES[s[i + 1]])
            i += 2
        else:
            out.append(ch)
            i += 1
    return ''.join(out)


def parse_string_literal(expr):
    """If ``expr`` starts with a complete string literal, return
    ``(raw_content, rest)``.

    ``raw_content`` is the text between the quotes (not yet unescaped);
    ``rest`` is the remaining expression text, ``""`` when the whole
    expression is just the literal. Returns ``None`` when ``expr`` does
    not start with a quote or the literal is unterminated.

    This replaces the old ``expr[1:-1]`` slice, which happily chopped
    the last character off expressions like ``"a" + "b"`` because they
    merely *start and end* with quotes.
    """
    if not expr or expr[0] not in ('"', "'"):
        return None
    end = scan_string(expr, 0)
    if end is None:
        return None
    return expr[1:end - 1], expr[end:]


def find_outside_strings(s, sub, start=0):
    """Index of the first occurrence of ``sub`` outside string literals,
    or -1 when there is none."""
    i = start
    n = len(s)
    while i < n:
        ch = s[i]
        if ch in ('"', "'"):
            end = scan_string(s, i)
            if end is None:
                break
            i = end
            continue
        if s.startswith(sub, i):
            return i
        i += 1
    return -1


def split_outside_strings(s, sep, maxsplit=-1):
    """Split ``s`` on ``sep``, ignoring separators inside string
    literals (so ``let msg be "to be or not"`` splits on the real
    ``be`` and never inside the message)."""
    parts = []
    current = []
    i = 0
    n = len(s)
    splits = 0
    while i < n:
        ch = s[i]
        if ch in ('"', "'"):
            end = scan_string(s, i)
            if end is None:
                current.append(s[i:])
                break
            current.append(s[i:end])
            i = end
            continue
        if (maxsplit < 0 or splits < maxsplit) and s.startswith(sep, i):
            parts.append(''.join(current))
            current = []
            splits += 1
            i += len(sep)
            continue
        current.append(ch)
        i += 1
    parts.append(''.join(current))
    return parts


def split_top_level_commas(s):
    """Split on commas that are outside strings and outside any
    ``()``/``[]``/``{}`` nesting. Used by ``return a, b``,
    ``print(a, b)`` and dictionary literals."""
    parts = []
    current = []
    depth = 0
    i = 0
    n = len(s)
    while i < n:
        ch = s[i]
        if ch in ('"', "'"):
            end = scan_string(s, i)
            if end is None:
                current.append(s[i:])
                break
            current.append(s[i:end])
            i = end
            continue
        if ch in '([{':
            depth += 1
        elif ch in ')]}':
            depth -= 1
        elif ch == ',' and depth == 0:
            parts.append(''.join(current).strip())
            current = []
            i += 1
            continue
        current.append(ch)
        i += 1
    tail = ''.join(current).strip()
    if tail:
        parts.append(tail)
    return parts


def net_bracket_depth(s):
    """Net count of open brackets in ``s``, ignoring brackets inside
    string literals.

    Used to decide whether a ``[``/``{`` expression continues on the
    next line. Counting brackets inside strings made the old
    interpreter swallow the following lines whenever a string happened
    to contain ``{``.
    """
    depth = 0
    i = 0
    n = len(s)
    while i < n:
        ch = s[i]
        if ch in ('"', "'"):
            end = scan_string(s, i)
            if end is None:
                break
            i = end
            continue
        if ch in '([{':
            depth += 1
        elif ch in ')]}':
            depth -= 1
        i += 1
    return depth


def is_single_braced(expr):
    """True when ``expr`` is exactly one ``{...}`` group — a dictionary
    literal — rather than something like ``{a: 1} == {b: 2}`` that merely
    starts with ``{`` and ends with ``}``."""
    if not expr.startswith('{') or not expr.endswith('}'):
        return False
    depth = 0
    i = 0
    n = len(expr)
    while i < n:
        ch = expr[i]
        if ch in ('"', "'"):
            end = scan_string(expr, i)
            if end is None:
                return False
            i = end
            continue
        if ch in '([{':
            depth += 1
        elif ch in ')]}':
            depth -= 1
            if depth == 0 and i != n - 1:
                return False
        i += 1
    return depth == 0


def replace_outside_strings(s, pairs):
    """Apply ``(old, new)`` replacements left to right, skipping text
    inside string literals.

    The natural-language operator translation used plain
    ``str.replace`` on the whole expression, so ``" is "`` inside a
    message became ``" == "`` whenever the string was part of a larger
    expression (``name + " is " + name`` printed ``Sam == Sam``).
    """
    out = []
    i = 0
    n = len(s)
    while i < n:
        ch = s[i]
        if ch in ('"', "'"):
            end = scan_string(s, i)
            if end is None:
                out.append(s[i:])
                break
            out.append(s[i:end])
            i = end
            continue
        for old, new in pairs:
            if s.startswith(old, i):
                out.append(new)
                i += len(old)
                break
        else:
            out.append(ch)
            i += 1
    return ''.join(out)
