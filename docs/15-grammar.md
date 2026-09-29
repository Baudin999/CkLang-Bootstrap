# 15. Grammar

The grammar is a file: `CkLang:src/cklang/Grammar.ckx`. It is written in CkLang, and
the parser is intended to be a generic, content-free engine that reads it and
knows no keyword, no production name and no declaration kind.

This chapter is the reference, and it documents the grammar **as the language
declares it** — the SOLL, not the IST. It is derived from `Grammar.ckx`.

> **Read this chapter against the rest of the book.** A production here says a
> form is *grammatical*; whether the bootstrap *delivers* it is what the
> DELIVERED and DESIGNED marks in chapters 2–14 answer, and
> [chapter 16](16-gaps.md) is the full ledger. The final section of this
> chapter — *Why the grammar file is `.ckx`* — names the six constructs in the
> file that are measured unreachable today, each pinned by a capability cell.

---

## The grammar is bounded, and that is a formal claim

There is no unbounded `*` anywhere. Every repetition carries a maximum; every
production carries a declared recursion depth.

> A context-free grammar with declared depth bounds is formally a **regular**
> language — bounding the depth collapses the pushdown automaton to a finite
> automaton whose stack is a fixed reservation of `depth × frame`.

Exceeding a bound is a **diagnostic**, never a stack overflow. The parser is
Law 1 applied to itself.

### Three properties, all machine-checked

A production set is a grammar only if it derives things. Three properties say
so, and each of them found live defects the day it landed:

- **REACHABLE** — every production is in the start symbol's transitive closure,
  with exactly two declared exceptions (the expression rung and the Pratt rung),
  each carrying its reason beside its name in an allow-list.
- **COMPOSING** — `depth(p) >= 1 + depth(q)` for every reference crossing out of
  a recursive component. A declared depth that does not cover what it references
  is a number, not a proof.
- **DECIDABLE** — every alternation is **ordered choice** (first arm that
  matches wins), and its arms are separable by **one token** unless the
  production declares the lookahead rule that separates them. A bounded-stack
  engine cannot backtrack, so the lookahead is content, not an implementation
  detail.

### The vocabulary is derived, not authored

There is no keyword list in the grammar file and no glyph table. The closed set
of quoted spellings across all reachable productions **is** the keyword and
punctuation list. No keyword exists that no production mentions.

That set is reconciled against the lexer's own tables in **both** directions on
every test run: a keyword the lexer can emit that no production mentions fails,
and a spelling the lexer cannot emit fails. The glyph half reconciles against
the union of the grammar and `Operators.ck`, because an operator glyph is
`Operators.ck`'s content — the grammar names the class, never the members.

### Where the numbers come from

Every `max N` and every declared depth is seeded from a **measured corpus
maximum**, and the measurement is not prose: the table is read and reconciled —
value and site — against the corpus measured on that run.

Two laws, because there are two kinds of bound:

- a **production's depth** is exactly **twice** its derived activation count —
  100% headroom, stated once, gated as an equality;
- a **`max N`** is a declared **language limit**: never below the measurement
  that floors it, and justified in writing by the multiple it takes or the
  external constant it shares.

---

## Terminals

| class | width | notes |
|---|---:|---|
| `ident` | 128 | alpha, alnum, `_` |
| `int_lit` | 24 | decimal, `0x`, `0b`, `0o` |
| `float_lit` | 32 | digits, sign, `.` |
| `str_lit` | 256 | `"…"` |
| `char_lit` | 4 | `'…'` |
| `pattern_lit` | 512 | `` `…` `` — scanned raw, **no escape table** |
| `claimed_lit` | 64 | a literal claimed by a `Literal<T>` impl |
| `glyph` | 3 | the operator alphabet, owned by `Operators.ck` |

The backtick pattern literal is scanned raw with no escapes, so source text ≡
DSL text: one reading, and the entire escape-bug class does not exist.

---

## The start symbol

```
source_file  ::=  module_header  decl{0,512}
```

A file holding only `mod Main` is legal.

```
module_header   ::=  'mod' ident provides_clause?
provides_clause ::=  'provides' type_expr
```

**The top-level alternation carries neither `mod` nor `let`.** A second `mod`
and a top-level `let` are both `E0013`. `mod` earns its keyword through the
header; `let` earns it through `stmt`.

```
decl ::= const_decl | fn_decl | record_decl | data_decl | newtype_decl
       | type_alias | trait_decl | impl_decl | actor_decl | effect_decl
       | operator_decl | test_decl
```

**The `config` block** is parsed by `ckc` and is not yet in `Grammar.ckx`:

```
config_block   ::=  ident '{' ( ( config_entry | config_binding ) ','? )* '}'
config_entry   ::=  ident ':' expr
config_binding ::=  config_path '<' '-' config_path
config_path    ::=  ident ( '::' ident )*
config_file    ::=  config_block*
```

*(DELIVERED — `ck_parser/src/config_block.rs`, cells
`config_block_names_the_entry_and_binds_a_provider` and
`config_environment_key_overrides_the_manifest`.)* The head `ident` is the
word `config`, a contextual word checked by the loader, which has the text
the parser lacks (another word is `E0013`, cell
`config_block_under_another_head_word_refuses`). A block is legal in
`project.ck` and is the whole of a `config.{env}.ck`, which carries no `mod`
header (`config_file`); anywhere else it is `E0613` (cell
`config_block_outside_the_configuration_pages_refuses`). The two `*` are unbounded in
the parser today: a `Grammar.ckx` row would bound them from a corpus
measurement, and none exists yet.

---

## The type rung

A type **is** an `or`-union; a single atom is the degenerate one-member case.

```
type_expr      ::=  type_atom sep 'or' max 32
type_atom      ::=  fn_ty | named_tuple_ty | type_path
type_path      ::=  ident ( '::' ident ){0,4} type_args?
type_args      ::=  '<' generic_arg sep ',' max 8 '>'
generic_arg    ::=  '_' | generic_value | type_expr
generic_value  ::=  generic_atom ( glyph generic_atom ){0,2}
generic_atom   ::=  int_lit | str_lit | ident
fn_ty          ::=  'Fn' '(' type_expr sep ',' max 16 ')' return_ty
named_tuple_ty ::=  '(|' tuple_field sep ',' max 16 '|)'
tuple_field    ::=  ( ident ':' )? type_expr
generic_param  ::=  ident ( ':' type_expr )?
generic_params ::=  '<' generic_param sep ',' max 8 '>'
return_ty      ::=  '->' type_expr
```

`ckc` also reads a **projection** as a `generic_atom`, which `Grammar.ckx` does
not carry yet: `ident '.' ident`, a parameter's bound (`a.size`,
[chapter 5](05-control.md)), and `ident ( '::' ident )? '.' ident`, a field
of a const record (`Project::measured.myfile`, [chapter 12](12-init.md))
*(DELIVERED — cells `a_local_const_record_field_is_a_size_argument`,
`project_const_field_bounds_a_list`)*.

`generic_arg` is ordered with a declared LL(2) rule: `_` and a literal head
decide in one token; an `ident` followed by a `glyph` is a **value**, an `ident`
followed by anything else is a **type** — which is why `type_expr` is last.

Three tuple forms, three homes: `Tuple<u8, usize>` is an ordinary type path; the
**named tuple type** `(| … |)` is the production above; the tuple **literal** is
an expression.

---

## Fields and attributes

```
field      ::=  ident ':' type_expr ( '=' expr )?
attr       ::=  ident ':' expr
attr_block ::=  '{' attr sep ',' max 8 '}'
```

`field` is `name: TYPE`; `attr` is `name: VALUE`. They are deliberately
different productions — conflating them would put `size: 8` into a type list.

---

## Type declarations

```
record_decl     ::=  'record' ident generic_params? composes_clause?
                     '{' field sep ',' max 64 '}'
composes_clause ::=  'composes' type_expr sep ',' max 8

variant         ::=  ident ( '(' type_expr sep ',' max 8 ')' )?
data_decl       ::=  'data' ident generic_params? composes_clause?
                     '{' variant sep ',' max 32 '}'

newtype_body    ::=  '=' type_expr | attr_block
newtype_decl    ::=  'newtype' ident generic_params? newtype_body? composes_clause?

type_alias      ::=  'type' ident generic_params? '=' type_expr
```

A `data`'s 32-case limit is `type_expr`'s or-union arity, because a `data` **is**
the union of its cases.

---

## Functions

```
const_decl    ::=  'const' ident ':' type_expr '=' expr ';'
rec_marker    ::=  'rec' '<' int_lit '>'
effect_clause ::=  'effect' type_expr sep ',' max 8
where_pred    ::=  type_path 'is' type_expr
where_clause  ::=  'where' where_pred ( ( ',' | 'and' ) where_pred ){0,8}
floor_body    ::=  '=' 'intrinsic' '.' ident '(' expr sep ',' max 8 ')'
fn_body       ::=  block | floor_body | '=' expr
fn_decl       ::=  'fn' rec_marker? ident generic_params?
                   '(' field sep ',' max 16 ')' return_ty?
                   effect_clause? where_clause? fn_body?
```

The `const_decl` trailing `;` is mandatory — without it, `E0086`.

---

## Traits, impls, effects

```
trait_const  ::=  'const' ident ':' type_expr
trait_member ::=  trait_const | fn_decl | field
trait_decl   ::=  'trait' ident generic_params? composes_clause?
                  '{' trait_member{0,64} '}'

impl_const   ::=  'const' ident ( ':' type_expr )? '=' expr
impl_member  ::=  impl_const | fn_decl
impl_decl    ::=  'impl' generic_params? type_expr '{' impl_member{0,64} '}'

effect_member ::=  fn_decl | test_block
effect_decl   ::=  'effect' ident '{' effect_member{0,64} '}'
```

One impl syntax — `impl TypePath<Args>`. There is no `impl … for …` anywhere.
An element-generic impl binds its type parameters first,
`impl<T> Collection<List<T, n>, T>`; a size is bound by appearing in the head.

---

## Actors

```
concurrency_clause ::=  'concurrency' int_lit
receive_slot       ::=  'fn'? 'receive' type_args '(' pattern ')'
                        return_ty? effect_clause? concurrency_clause? block
actor_member       ::=  receive_slot | let_stmt | state_block | test_block | fn_decl
actor_decl         ::=  'actor' ident provides_clause? '{' actor_member{0,64} '}'
```

Declared LL(2): `fn` opens both a receive slot and a helper; the **second** token
— `receive` versus a name — separates them.

---

## Tests

```
test_decl    ::=  'test' fn_decl
seed_fn      ::=  'seed' fn_decl
state_field  ::=  ident ':' type_expr '=' expr
state_block  ::=  'state' '{' state_field sep ',' max 64 '}'
test_member  ::=  state_block | seed_fn | receive_slot | fn_decl
test_block   ::=  'test' '{' test_member{0,64} '}'
```

---

## Operators

```
operator_decl ::=  'operator' ident glyph attr_block
                   '(' field sep ',' max 16 ')' return_ty '=' expr
```

The glyph is a token **class**, never an enumerated set. `Operators.ck` declares
which glyphs exist, so a new operator is one declaration there and no grammar
edit.

---

## The statement rung

```
block ::=  '{' stmt{0,256} expr? '}'

stmt  ::=  let_stmt | defer_stmt | return_stmt | trap_stmt
        |  while_stmt | for_stmt | if_expr | match_expr | expr ';'

let_stmt     ::=  'let' 'mut'? ident ( ':' type_expr )? '=' expr ';'
defer_stmt   ::=  'defer' expr ';'
return_stmt  ::=  'return' expr? ';'
trap_stmt    ::=  'trap' '(' pattern ')' block
while_stmt   ::=  'while' '<' int_lit '>' expr block
for_stmt     ::=  'for' pattern 'in' expr block
```

Declared lookahead: the eight keyword arms decide in one token; the trailing
expression arm is the ordered-choice default. The block-opening forms are
**self-terminating** — a `{ … }` closes the statement without a `;` — which is
what keeps the last arms apart without unbounded lookahead.

---

## Branching

```
else_if        ::=  'else' 'if' expr block
else_block     ::=  'else' block
if_expr        ::=  'if' expr block else_if{0,16} else_block?

when_guard     ::=  'when' expr
match_arm_body ::=  block | expr
match_arm      ::=  pattern when_guard? '->' match_arm_body
match_expr     ::=  'match' expr '{' match_arm sep ',' max 64 '}'
```

The else-if chain is a bounded **repetition**, not recursion: `if` referencing
itself would open a cycle with no corpus fixpoint.

---

## The expression rung

```
literal     ::=  int_lit | float_lit | str_lit | char_lit
              |  pattern_lit | claimed_lit | 'true' | 'false'
list_lit    ::=  '[' expr sep ',' max 128 ']'
tuple_lit   ::=  '(|' expr sep ',' max 16 '|)'
lambda_expr ::=  '(' field sep ',' max 16 ')' '=>' expr
```

`true` and `false` are lexed as **keywords** rather than as claimed literals —
the one literal form the claim vocabulary does not reach.

---

## The Pratt rung — tails, not productions

The expression grammar is a precedence-climbing engine over `Operators.ck` rows.
A **tail** is applied by that engine to a left operand it already has; it is
never entered by a reference from above. Spelling these as tails is what keeps
the grammar left-recursion-free — the property the regularity claim rests on.

```
with_tail      ::=  'with' 'mut'? expr
range_tail     ::=  ( '..' | '..=' ) expr
type_test_tail ::=  'is' 'not'? type_expr
member_tail    ::=  '.' ident
turbofish      ::=  '::' '<' generic_arg sep ',' max 8 '>'
```

`.` reads a member's **value**; `::` is the path and projection operator. The
turbofish is postfix — it attaches to a path or literal already parsed
(`Floor::load::<Int>`, `[]::<ClientId, 100>`).

> A range is grammatical but is **only** usable as a `for`-loop iterable. There
> is no first-class Range value, and a range as an **index** is `E0735` (probe
> `12-range-view`).

---

## Why the grammar file is `.ckx` and not `.ck`

The module loader discovers `.ck` and `.ckh` only, so a `.ckx` in the standard
library directory is **inert**: neither parsed, linked, nor sized. That is
deliberate.

The file is written as the language **intends** it, not as today's compiler
happens to accept it, and six of its constructs are *measured* to be unreachable
today — each pinned by a capability cell rather than argued about in prose:

| construct | why it does not reach today |
|---|---|
| `impl Syntax<T>` | any impl filling a trait `const` is settled *as* a `Literal` claim (the detector is structural by design), so it is refused `E0755` |
| a trait `const` at all | the same, for an ordinary non-pattern `const` — a property of trait fields, not of backticks |
| the `GForm` payload union | it builds, but constructing one does not lower |
| `GForm`'s recursion | CkLang has `fn rec<N>` but no **type**-level depth marker, so a recursive `data` sizes as unbounded — and an unbounded stdlib member violates Law 1 |
| the `Terminal` records | they name a private module's closed classes; that module has no header, so the vocabulary is sealed inside it (`E0302`) |
| a top-level `let` or second `mod` | `E0013` — which is why `decl` carries neither |

The `.ckx` retires in the commit that makes every line in it compile **and**
size. Until then it is a specification that cannot lie about being implemented,
because the loader cannot see it.

---

**Next:** [What is not delivered](16-gaps.md)
