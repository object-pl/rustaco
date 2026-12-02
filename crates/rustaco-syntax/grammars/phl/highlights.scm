; Highlights for the Phenome Language (PHL 0.1).
; The grammar colours, the compiler checks: names, states and literals come from
; the tree; keywords are the anonymous tokens the parser recognises.

; ---- comments and tags ------------------------------------------------------

(comment) @comment
(tag) @attribute

; ---- literals ---------------------------------------------------------------

(string) @string
(regex) @regexp
(number) @number
(duration) @number
(percent) @number
(datetime) @number
(time) @number
(bool) @constant.builtin

; ---- declaration keywords ---------------------------------------------------

[
  "actor" "token" "can" "use" "extend" "replace" "abstract"
  "remove" "add" "of" "ref" "record"
  "code" "python" "csharp"
  "scenario" "diagram"
  "like" "as"
] @keyword

(end) @keyword
(calendar_declaration) @keyword

; ---- member keywords --------------------------------------------------------

[
  "start" "terminate" "many" "any" "not" "each" "per" "xor" "and" "or"
  "self" "match"
] @keyword

[
  "every" "takes" "set" "initial" "capacity" "route" "batch"
  "on" "stopwatch"
  "horizon" "warmup" "seed" "work-hours" "work-days"
] @keyword

; ---- value types --------------------------------------------------------------

[
  "text" "int" "number" "bool" "date" "datetime" "duration"
] @type.builtin

; ---- operators and punctuation ------------------------------------------------

[
  "->" "+" ".." "=" "!=" "<" "<=" ">" ">=" "?"
] @operator

[ "[" "]" "(" ")" ] @punctuation.bracket
[ "," ":" ] @punctuation.delimiter

; ---- names --------------------------------------------------------------------

(actor_declaration name: (identifier) @type)
(actor_declaration type: (identifier) @type)
(actor_declaration label: (string) @string)

(token_declaration name: (identifier) @type)
(token_declaration type: (identifier) @type)
(token_declaration of: (identifier) @type)

(can_declaration name: (identifier) @function)
(can_declaration label: (string) @string)

(diagram_declaration name: (identifier) @type)
(diagram_declaration title: (string) @string)
(scenario_declaration name: (identifier) @type)

(use library: (identifier) @namespace)
(use library: (qualified_name) @namespace)
(qualified_name) @namespace

; ---- patterns, states, fields ---------------------------------------------------

(pattern token: (identifier) @type)
(pattern token: (qualified_name) @namespace)
(state_value (identifier) @constant)
(field_comparison (identifier) @property)
(match_clause (identifier) @property)

; Bare identifiers in lines are states of the automaton or names in a setting.
(line (identifier) @constant)
(setting (identifier) @constant)
