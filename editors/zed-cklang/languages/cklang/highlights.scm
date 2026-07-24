; CkLang — context-aware highlighting.
;
; Not token coloring: every identifier is colored by WHERE ITS VALUE COMES
; FROM. The grammar gives each binding role a distinct node, so the queries
; below can trace lineage without a symbol table:
;
;   @variable.parameter        — entered through the signature (caller lineage)
;   @variable.definition       — born here by `let` (immutable)
;   @variable.special.mutable  — born here by `let mut` (may be re-written)
;   @variable.special.state    — actor-scope `let mut`: the ONLY persistent state
;   @variable.special.mutation — a `with mut` write site (every write is visible)
;   @variable.pattern          — born by destructuring (match / for / catch)
;   @attribute.effect          — a capability: the function's side-channel lineage
;   @preproc                   — `intrinsic.<opcode>`: a floor leaf, one machine op
;   @number.bound              — a compile-time bound (`while<N>`, `rec<N>`, `List<T, N>`)
;
; Ordering matters: general rules first, refinements later (last match wins).

; ── base ─────────────────────────────────────────────────────────────────
(identifier) @variable

; Pascal-case names anchor modules/types wherever they appear
((identifier) @type
 (#match? @type "^[A-Z]"))

; ── comments & prose ─────────────────────────────────────────────────────
(line_comment) @comment
(doc_comment) @comment.doc
(prose) @comment.doc

; ── literals ─────────────────────────────────────────────────────────────
(int_literal) @number
(float_literal) @number
(bool_literal) @boolean
(char_literal) @string.special
(string_literal) @string
(escape_sequence) @string.escape
(pattern_literal) @string.regex

; ── punctuation ──────────────────────────────────────────────────────────
["(" ")" "[" "]" "{" "}" "(|" "|)"] @punctuation.bracket
["," ";" ":" "::" "."] @punctuation.delimiter

; ── operators ────────────────────────────────────────────────────────────
["+" "-" "*" "/" "%" "++" "<<" ">>" "<" "<=" ">" ">=" "==" "!="
 "&" "^" "|" "&&" "||" "~" "!" "=" "->" "=>" "<-" ".."] @operator
(operator_symbol) @operator

; generic angles are brackets, not comparisons
(type_arguments ["<" ">"] @punctuation.bracket)
(generic_parameters ["<" ">"] @punctuation.bracket)
(recursion_bound ["<" ">"] @punctuation.bracket)

; ── keywords ─────────────────────────────────────────────────────────────
["mod" "type" "newtype" "record" "data" "trait" "impl" "const" "fn"
 "let" "actor" "operator" "prefix" "infix" "precedence" "config"
 "provides" "composes" "where" "test" "seed" "state" "effect"] @keyword

["if" "then" "else" "match" "when" "for" "in" "while"
 "return" "defer" "catch" "trap"] @keyword

["mut" "with" "rec"] @keyword

["is" "not" "and" "or"] @keyword

(trait_reference) @keyword
(wildcard_pattern) @punctuation.special
(wildcard_type) @punctuation.special

; ── types ────────────────────────────────────────────────────────────────
(type_identifier (identifier) @type)
(type_parameter_identifier) @type.parameter

; the closed scalar roster — the floor's leaves
((type_identifier (identifier) @type.builtin)
 (#match? @type.builtin "^(i8|i16|i32|i64|u8|u16|u32|u64|f8|f16|f32|f64|usize|Size|Bool|bit|byte|Char|Int|Float|Unit|Nothing|String|EmptyString|Region|Address|TickHandle)$"))

; ── declarations: names at their birth site ──────────────────────────────
(type_alias name: (type_identifier (identifier) @type.definition))
(newtype_declaration name: (type_identifier (identifier) @type.definition))
(record_declaration name: (type_identifier (identifier) @type.definition))
(data_declaration name: (type_identifier (identifier) @type.definition))
(trait_declaration name: (type_identifier (identifier) @type.definition))
(module_declaration name: (module_identifier (identifier) @type.module))

; the actor — the one runtime boundary
(actor_declaration name: (type_identifier (identifier) @type.actor))

; ── effects: the capability lineage ──────────────────────────────────────
(effect_declaration name: (effect_identifier (identifier) @attribute.effect))
(module_declaration capability: (effect_identifier (identifier) @attribute.effect))
(config_binding capability: (effect_identifier (identifier) @attribute.effect))
(config_binding provider: (module_identifier (identifier) @type.module))
(effect_capability (identifier) @attribute.effect)

; ── fields & projections ─────────────────────────────────────────────────
(field_identifier (identifier) @property)
(field_declaration name: (field_identifier (identifier) @property.definition))
(state_field name: (field_identifier (identifier) @variable.special.state))

; ── variants (tag lineage) ───────────────────────────────────────────────
(variant name: (variant_identifier (identifier) @variant))
((scoped_expression member: (identifier) @variant)
 (#match? @variant "^[A-Z]"))
(variant_pattern (path (identifier) @variant .))
(constructor_pattern type: (path (identifier) @variant .))
(record_pattern type: (path (identifier) @type .))

; ── functions ────────────────────────────────────────────────────────────
(function name: (function_identifier (identifier) @function.definition))

; the actor boundary surface: spawn / receive / main
((function name: (function_identifier (identifier) @function.special))
 (#match? @function.special "^(receive|spawn|main)$"))

; `fn receive<Inc>` — the message type IS the dispatch
((function
   name: (function_identifier (identifier) @_recv)
   generics: (generic_parameters (generic_parameter name: (type_parameter_identifier) @type.message)))
 (#eq? @_recv "receive"))

; call sites
(call_expression function: (identifier) @function)
(call_expression function: (scoped_expression member: (identifier) @function))
(call_expression function: (specialization_expression value: (identifier) @function))
(call_expression function: (specialization_expression value: (scoped_expression member: (identifier) @function)))
(call_expression function: (projection_expression field: (field_identifier (identifier) @function.method)))

; constructor calls (a value is BORN here)
((call_expression function: (identifier) @constructor)
 (#match? @constructor "^[A-Z]"))
((call_expression function: (scoped_expression member: (identifier) @constructor))
 (#match? @constructor "^[A-Z]"))

; ── coercions: `x::u8` — the width/target is part of the value's story ───
((scoped_expression member: (identifier) @type.builtin)
 (#match? @type.builtin "^(i8|i16|i32|i64|u8|u16|u32|u64|f8|f16|f32|f64|usize|Size|Bool|bit|byte|Char|Int|Float|Unit|String)$"))

; ── the floor: `intrinsic.<opcode>` is a machine emission, verbatim ──────
(intrinsic_reference) @preproc
(projection_expression
  value: (intrinsic_reference)
  field: (field_identifier (identifier) @preproc))

; ── value lineage: where a name comes from ───────────────────────────────
; born by destructuring (match arm, for loop, catch/trap)
(binding_pattern (identifier) @variable.pattern)

; entered through the signature
(parameter name: (parameter_identifier (identifier) @variable.parameter))

; born by `let` — immutable, this is its one value, forever
(let_declaration pattern: (binding_pattern (identifier) @variable.definition))
(let_declaration pattern: (typed_pattern pattern: (binding_pattern (identifier) @variable.definition)))

; born by `let mut` — this name can be re-written (watch for @…mutation sites)
(let_declaration "mut" pattern: (binding_pattern (identifier) @variable.special.mutable))
(let_declaration "mut" pattern: (typed_pattern pattern: (binding_pattern (identifier) @variable.special.mutable)))

; actor-scope `let mut` — THE persistent state, alive across dispatches
(state_declaration pattern: (binding_pattern (identifier) @variable.special.state))
(state_declaration pattern: (typed_pattern pattern: (binding_pattern (identifier) @variable.special.state)))

; a `with mut` write site — every mutation in the program is one of these
(with_expression target: (identifier) @variable.special.mutation "mut")

; ── bounds: every compile-time maximum, visible ──────────────────────────
(while_statement bound: (int_literal) @number.bound)
(recursion_bound bound: (int_literal) @number.bound)
(type_arguments (int_literal) @number.bound)

; ── consts ───────────────────────────────────────────────────────────────
(const_identifier) @constant
