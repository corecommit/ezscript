; Indentation for bracketed expressions (they may span several lines).
(_
  "["
  "]" @end) @indent

(_
  "("
  ")" @end) @indent

(_
  "{"
  "}" @end) @indent

; Named anchors for `decrease_indent_patterns` in config.toml, so that
; `elif` / `else` / `catch` lines align with the header they belong to.
(if_statement) @start.if
(elif_clause) @start.elif
(else_clause) @start.else
(try_statement) @start.try
(function_definition) @start.function
(for_each_statement) @start.for
(while_statement) @start.while
(loop_statement) @start.loop
