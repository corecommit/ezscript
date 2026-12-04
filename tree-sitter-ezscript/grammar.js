/**
 * @file Tree-sitter grammar for EzScript
 *
 * EzScript is a beginner-friendly, English-like scripting language implemented
 * by the `ez` interpreter (crate `ezscript`). The language is
 * indentation-based (like Python): block headers end with `:` or `then` and
 * their bodies are indented one level deeper.
 *
 * NEWLINE, INDENT and DEDENT tokens are produced by the external scanner in
 * src/scanner.c, following the approach of tree-sitter-python. String
 * delimiters (which quotes open/close a literal, and where a `{...}`
 * interpolation placeholder begins) are also tracked by that scanner, so that
 * string content is colored even when it contains `#` (which would otherwise
 * be swallowed by comment tokens).
 */

module.exports = grammar({
  name: 'ezscript',

  externals: $ => [
    $._newline,
    $._indent,
    $._dedent,
    $.string_start,
    $._string_content,
    $.string_end,
    $._interp_open,
  ],

  extras: $ => [
    $.comment,
    /[\s\f\uFEFF\u2060\u200B]|\r?\n/,
  ],

  word: $ => $.identifier,

  conflicts: $ => [
    // `xs[0] += 1` vs an expression statement starting with `xs[0]`:
    // GLR holds both until it sees `+=` or the end of the expression.
    [$.augmented_assignment, $.expression],
    // Natural-language operators share prefixes (`is` / `is not` /
    // `is not equal to`); GLR resolves them by the words that follow.
    [$.is_not_equal_to, $.is_not, $.is],
  ],

  rules: {
    source_file: $ => repeat($._statement),

    _statement: $ => choice(
      $._simple_statement,
      $._block_statement,
    ),

    // ------------------------------------------------------------------
    // Simple statements (a single line, terminated by a newline)
    // ------------------------------------------------------------------

    _simple_statement: $ => seq(
      $._simple_statement_kind,
      $._newline,
    ),

    _simple_statement_kind: $ => choice(
      $.let_statement,
      $.augmented_assignment,
      $.print_statement,
      $.return_statement,
      $.throw_statement,
      $.break_statement,
      $.continue_statement,
      $.wait_statement,
      $.write_file_statement,
      $.expression_statement,
    ),

    let_statement: $ => seq(
      'let',
      choice(
        // let name be ..., let a, b be ...
        seq(field('name', $.identifier), repeat(seq(',', field('name', $.identifier)))),
        // let xs[0] be ..., let grid[1][2] be ...
        seq(field('name', $.identifier), repeat1(seq('[', field('index', $.expression), ']'))),
      ),
      'be',
      choice(
        // let content be read file "notes.txt"
        seq('read', 'file', field('value', $.expression)),
        field('value', $.expression),
      ),
    ),

    augmented_assignment: $ => seq(
      field('name', $.identifier),
      repeat(seq('[', field('index', $.expression), ']')),
      choice('+', '-', '*', '/', '//', '%', '**'),
      '=',
      field('value', $.expression),
    ),

    print_statement: $ => seq(
      'print',
      '(',
      optional(seq($.expression, repeat(seq(',', $.expression)))),
      ')',
    ),

    return_statement: $ => seq(
      'return',
      optional(seq($.expression, repeat(seq(',', $.expression)))),
    ),

    throw_statement: $ => seq('throw', field('value', $.expression)),

    break_statement: $ => 'break',

    continue_statement: $ => 'continue',

    wait_statement: $ => seq(
      'wait',
      field('duration', $.expression),
      choice('second', 'seconds'),
    ),

    write_file_statement: $ => seq(
      choice('write', 'append'),
      field('content', $.expression),
      'to',
      'file',
      field('path', $.expression),
    ),

    expression_statement: $ => $.expression,

    // ------------------------------------------------------------------
    // Block statements (a header line, then an indented body)
    // ------------------------------------------------------------------

    _block_statement: $ => choice(
      $.if_statement,
      $.loop_statement,
      $.while_statement,
      $.for_each_statement,
      $.function_definition,
      $.try_statement,
    ),

    // `:` or the word `then` after a block header
    _block_end: $ => choice(':', 'then'),

    if_statement: $ => seq(
      'if',
      field('condition', $.expression),
      $._block_end,
      $.block,
      repeat($.elif_clause),
      optional($.else_clause),
    ),

    elif_clause: $ => seq(
      'elif',
      field('condition', $.expression),
      $._block_end,
      $.block,
    ),

    else_clause: $ => seq('else', optional(':'), $.block),

    loop_statement: $ => seq(
      'loop',
      field('count', $.expression),
      'times',
      $._block_end,
      $.block,
    ),

    while_statement: $ => seq(
      'while',
      field('condition', $.expression),
      $._block_end,
      $.block,
    ),

    for_each_statement: $ => seq(
      'for',
      'each',
      field('variable', $.identifier),
      'in',
      field('iterable', $.expression),
      $._block_end,
      $.block,
    ),

    function_definition: $ => seq(
      'function',
      field('name', $.identifier),
      '(',
      optional(seq($.parameter, repeat(seq(',', $.parameter)))),
      ')',
      $._block_end,
      $.block,
    ),

    parameter: $ => seq(
      field('name', $.identifier),
      optional(seq('=', field('default', $.expression))),
    ),

    try_statement: $ => seq(
      'try',
      ':',
      field('body', $.block),
      'catch',
      optional(field('variable', $.identifier)),
      ':',
      field('handler', $.block),
    ),

    block: $ => seq(
      $._indent,
      repeat1($._statement),
      $._dedent,
    ),

    // ------------------------------------------------------------------
    // Comments and strings
    // ------------------------------------------------------------------

    comment: $ => token(seq('#', /[^\n]*/)),

    string: $ => seq(
      $.string_start,
      repeat(choice($.escape_sequence, $.interpolation, $._string_content)),
      $.string_end,
    ),

    // `{expression}` inside a string literal. The opening brace is an
    // external token: the scanner only produces it when a matching `}`
    // actually follows on the same line, so a lone `{` stays literal —
    // exactly like the interpreter, which keeps unmatched braces verbatim.
    interpolation: $ => seq(
      $._interp_open,
      field('expression', $.expression),
      '}',
    ),

    // The interpreter consumes any character after a backslash (unknown
    // escapes are kept verbatim), so this covers every possible pair.
    escape_sequence: $ => token.immediate(seq('\\', choice(/./, /\r?\n/))),

    // ------------------------------------------------------------------
    // Expressions
    //
    // Precedence, loosest to tightest, mirrors the interpreter's parser:
    //   or < and < not < comparison < add < mul < unary minus < ** < postfix
    // ------------------------------------------------------------------

    expression: $ => choice(
      $.binary_expression,
      $.unary_expression,
      $.call_expression,
      $.method_call,
      $.subscript_expression,
      $.identifier,
      $.number,
      $.string,
      $.list,
      $.dictionary,
      $.parenthesized_expression,
    ),

    binary_expression: $ => choice(
      prec.left(1, seq(
        field('left', $.expression),
        'or',
        field('right', $.expression),
      )),
      prec.left(2, seq(
        field('left', $.expression),
        'and',
        field('right', $.expression),
      )),
      prec.left(4, seq(
        field('left', $.expression),
        $._comparison_operator,
        field('right', $.expression),
      )),
      prec.left(5, seq(
        field('left', $.expression),
        choice('+', '-'),
        field('right', $.expression),
      )),
      prec.left(6, seq(
        field('left', $.expression),
        choice('*', '/', '//', '%'),
        field('right', $.expression),
      )),
      // right-associative; unary minus binds looser: -2**2 == -(2**2)
      prec.right(8, seq(
        field('left', $.expression),
        '**',
        field('right', $.expression),
      )),
    ),

    // Natural-language comparison operators, merged into single tokens by
    // the interpreter's lexer. Named rules with escalating static
    // precedence so GLR prefers the longer phrase.
    _comparison_operator: $ => choice(
      '==', '!=', '<=', '>=', '<', '>', 'in',
      prec(3, $.is_not_equal_to),
      prec(3, $.not_equal_to),
      prec(3, $.greater_or_equal_to),
      prec(3, $.lesser_or_equal_to),
      prec(2, $.is_equal_to),
      prec(2, $.greater_than),
      prec(2, $.less_than),
      prec(1, $.is_not),
      prec(1, $.not_in),
      prec(1, $.is),
    ),

    is_not_equal_to: $ => seq('is', 'not', 'equal', 'to'),
    not_equal_to: $ => seq('not', 'equal', 'to'),
    greater_or_equal_to: $ => seq('greater', 'or', 'equal', 'to'),
    lesser_or_equal_to: $ => seq('lesser', 'or', 'equal', 'to'),
    is_equal_to: $ => seq('is', 'equal', 'to'),
    greater_than: $ => seq('greater', 'than'),
    less_than: $ => seq('less', 'than'),
    is_not: $ => seq('is', 'not'),
    not_in: $ => seq('not', 'in'),
    is: $ => 'is',

    unary_expression: $ => choice(
      prec(3, seq('not', field('operand', $.expression))),
      prec(7, seq('-', field('operand', $.expression))),
    ),

    call_expression: $ => prec.left(9, seq(
      field('function', $.expression),
      field('arguments', $.argument_list),
    )),

    method_call: $ => prec.left(9, seq(
      field('object', $.expression),
      '.',
      field('method', $.identifier),
      field('arguments', $.argument_list),
    )),

    subscript_expression: $ => prec.left(9, seq(
      field('object', $.expression),
      '[',
      field('index', $.expression),
      ']',
    )),

    argument_list: $ => seq(
      '(',
      optional(seq($.expression, repeat(seq(',', $.expression)))),
      ')',
    ),

    parenthesized_expression: $ => seq('(', $.expression, ')'),

    list: $ => seq(
      '[',
      optional(seq($.expression, repeat(seq(',', $.expression)))),
      ']',
    ),

    dictionary: $ => seq(
      '{',
      optional(seq($.pair, repeat(seq(',', $.pair)))),
      '}',
    ),

    pair: $ => seq(
      field('key', $.expression),
      ':',
      field('value', $.expression),
    ),

    identifier: $ => /[A-Za-z_][A-Za-z0-9_]*/,

    number: $ => /\d+(\.\d+)?/,
  },
});
