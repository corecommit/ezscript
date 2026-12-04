; EzScript syntax highlighting for Zed.
;
; Generic rules come first: later, more specific patterns override them
; (the same convention as Zed's built-in language queries).

(identifier) @variable

; loop_index is provided by `loop N times:` blocks
((identifier) @variable.special
  (#eq? @variable.special "loop_index"))

; --- comments, strings, numbers ------------------------------------------

(comment) @comment

(string) @string

(escape_sequence) @string.escape

(number) @number

; --- keywords -----------------------------------------------------------

[
  "let"
  "be"
  "if"
  "then"
  "elif"
  "else"
  "while"
  "loop"
  "times"
  "for"
  "each"
  "in"
  "function"
  "return"
  "throw"
  "try"
  "catch"
] @keyword

; these statement rules are exactly the keyword token
(break_statement) @keyword
(continue_statement) @keyword

; I/O keywords (they double as ordinary words in other positions, but the
; grammar only produces these tokens in keyword positions)
[
  "print"
  "wait"
  "second"
  "seconds"
  "write"
  "append"
  "read"
  "to"
  "file"
] @keyword

[
  "and"
  "or"
  "not"
] @keyword.operator

; --- operators ----------------------------------------------------------

[
  "+"
  "-"
  "*"
  "/"
  "//"
  "%"
  "**"
  "=="
  "!="
  "<"
  ">"
  "<="
  ">="
  "="
] @operator

; natural-language comparison operators
[
  (is)
  (is_not)
  (is_equal_to)
  (is_not_equal_to)
  (not_equal_to)
  (not_in)
  (greater_than)
  (less_than)
  (greater_or_equal_to)
  (lesser_or_equal_to)
] @operator

; --- punctuation --------------------------------------------------------

[
  "("
  ")"
  "["
  "]"
  "{"
  "}"
] @punctuation.bracket

[
  ","
  ":"
  "."
] @punctuation.delimiter

; --- functions and calls ------------------------------------------------

(function_definition
  name: (identifier) @function)

(method_call
  method: (identifier) @function.method)

(call_expression
  function: (expression (identifier) @function))

(call_expression
  function: (expression (identifier) @function.builtin)
  (#any-of? @function.builtin
    "len" "str" "type" "int" "float" "abs" "min" "max" "sum" "round"
    "sorted" "range" "random" "choice" "input"))

; --- variables in special roles -----------------------------------------

(let_statement
  name: (identifier) @variable)

(augmented_assignment
  name: (identifier) @variable)

(parameter
  name: (identifier) @variable.parameter)

(for_each_statement
  variable: (identifier) @variable.parameter)

(try_statement
  variable: (identifier) @variable.parameter)

; dictionary keys
(pair
  key: (expression (string) @property))
