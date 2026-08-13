# plan_grammar.md — the grammar is CkLang; the front end is a generic engine over it

> **STATUS: ACTIVE — drives current work (2026-08-13).** Siblings: [plan_sizes.md](plan_sizes.md) (consumer — resumes on §6/Stage 4)
> and [plan_determinism.md](plan_determinism.md) (sibling — the live-violation
> register; its one owned work item, the unbounded gate, does not wait on this plan). Per CLAUDEv2 §6 all other plans are
> historical unless stated otherwise.

The principle, inherited from the literals plan (now [docs/literals.md](docs/literals.md)): **"Rust holds mechanism,
CkLang holds content."** The lexer already lives by it; this plan brings the
parser — the context-free half — under the same law.

**Owner framing (2026-08-12):** *"The root of the `record` and `data` problem is
that we have no syntax for it in CkLang. Our record is parsed purely in Rust
which is why we are not able to iterate over the fields. Just like our world
types and just like our newtypes we need a pure CkLang syntax to define records
and data. I even think we need an actual EBNF parser and that EBNF literally IS
CkLang. The reason we need that is because of the manifest typing and size
calculations."*

**Owner scope addition (2026-08-13):** the plan covers the whole front end in
pipeline order — the grammar DSL itself, lexing, parsing, type checking,
validation, resolution — ending at the size calculation. Full size information is
the goal: types, world types, sums, products, tuples, **functions (frame + full
call-stack)**, modules. That last item sets Stage 5's status (§8, P5).

---

## 1. The gap, measured

Everything the language is made of is CkLang content read by a generic engine —
**except the shape of a declaration itself**:

| construct | defined in |
|---|---|
| the literal grammar | `LiteralDSL.ck` + `impl Literal<T>` claims in `Types.ck` |
| the ISA | `Floor.ck` |
| the operators | `Operators.ck` |
| the world types | `Types.ck` |
| **the declaration forms** | **`src/rust/crates/ck_parser/src/*.rs` — Rust only** |

```
fn_decl.rs 606 · type_expr.rs 378 · trait_decl.rs 227 · test_decl.rs 226
impl_decl.rs 200 · type_decl.rs 153 · operator_decl.rs 139     = 1,929 L
```

and **zero** `.ck` source defining what a `record`, a `data`, a field, or a tuple
*is*. A record has no CkLang-level existence: its fields live in the Rust CST and
the interner and nowhere else. That is why

```
Person.size == Person::Name.size + Person::Age.size
```

cannot be written at any price — no construct enumerates `Person`'s components —
and why `plan_sizes.md` is blocked on this plan, not a peer of it.

**The payoff chain, and it only runs in this order:**

```
grammar is CkLang  →  a declaration is CkLang data  →  its components are
enumerable  →  Σ / max+tag are ordinary CkLang  →  sizes are CkLang  →
every footprint is provable from source
```

---

## 2. The DSL — `Grammar.ckx`, one rung above `LiteralDSL.ck`

**[CONFIRMED — owner, 2026-08-13]** — the owner ordered this surface written,
which confirms it by conduct (P1, P2, D8 below). The *relationship* (content in
a root unit, generic engine in Rust, closed form set pinned by an arch-test) was
already the locked `LiteralDSL` pattern.

**The file is `Grammar.ckx`, not `Grammar.ck` (owner, 2026-08-13).** `ck_load`'s
L2 discovery admits `.ck`/`.ckh` only, so a `.ckx` in the stdlib directory is
INERT — which lets the file be written as the language INTENDS it rather than
degraded to what today's compiler accepts. Stages 1 and 1b measured five reasons
that matters, each now a capability cell: `impl Syntax<T>` is settled as a
`Literal` claim (E0755 — the detector is structural by design, "never by matching
the trait name"); the `GForm` set builds but does not lower (`PayloadLayout`);
`GForm` is a recursive `data` with no type-level depth marker, so `ckc sizes`
reports it **unbounded** — a §1 violation the moment it entered the closure; and
the terminal layer cannot NAME `LiteralDSL.ck`'s character classes, because that
module has no header and its class consts are E0302 private (§3.1).
Stage 2/3 retires the `.ckx` in the commit that makes every line compile AND
size.

`LiteralDSL.ck:15-19` draws THE LINE: a literal is a **regular** language — "no
recursion, no nesting, linear scan"; "anything context-free is the PARSER's, a
separate phase" — and forbids recursion twice more (`:24`, `:71`: "NO recursion,
NO unbounded `*` — those are the parser's, one rung up"). `Grammar.ckx` is that
rung. Its DSL is the lexer's DSL **plus exactly two powers** — the two things
`LiteralDSL` explicitly deferred — and nothing else:

1. **`Ref`** — a production may reference another production (recursion), and
2. **`Alt` over forms** — alternation between whole alternatives, not just
   single chars.

Both arrive **bounded**. There is still no unbounded `*` anywhere.

### 2a. The claim vocabulary — `Syntax<T>` mirrors `Literal<T>`

`LiteralDSL.ck:43` claims a literal with `trait Literal<T> { markers, pattern,
from_literal }`. A declaration form is claimed the same way:

```
mod Grammar

// A bounded-CF grammar source (the backtick DSL below). `depth` is the
// production's declared recursion bound — rec<N> for grammars: the engine's
// stack for this production is depth × frame, computed, never grown.
newtype Production<depth: Size> = String<512>

// Per claim, the checker SYNTHESIZES a structural record from the pattern's
// named captures (§2d) and types `from_syntax`'s parameter with it — the same
// capture-synthesis law LiteralDSL.ck:39-41 declares for `Captures`.
trait Syntax<T> {
   const production: Production<16>       // the form being claimed
   fn    from_syntax(caps: Captures) -> T // captures → the core declaration; foldable
}
```

`from_syntax` is where sugar lives: it is the `from_literal` of declarations —
a foldable, compile-time body mapping the captured record onto core forms. The
`data`-is-sugar law becomes one of these bodies (§2c), not a `ck_parser` arm.

### 2b. The closed grammar-form set

Every node of a `Production` is exactly one of these; the Rust engine implements
this set and nothing else, and **an arch-test pins it closed** — `G1` and `G2` in
`tests/architecture/grammar.rs`, built by Stage 1 for both DSLs (the pin was
missing for either until then; `architecture/literals.rs` holds one unrelated
test). The file is the source of truth for the widths; this is the shape:

```
data TokenClass { Ident, IntLit, FloatLit, StrLit, ClaimedLit, Glyph }

data GForm {
   Tok(String<12>),               // one lexer token, by exact spelling: 'record' '{' ':'
   Class(TokenClass),             // a token class
   Seq(List<GForm, 16>),          // juxtaposition, in order
   Alt(List<GForm, 32>),          // finite alternation between alternatives  ← new power #2
   Rep(GForm, u16, u16),          // p{k,m} — bounded repetition; surface `+ max N`, `sep max N`
   Opt(GForm),                    // p?
   Ref(String<32>),               // reference to a named production            ← new power #1
   Cap(String<32>, GForm),        // <name: p> — named capture → a field on the synthesized record
}
```

**The backtick is precedent, not invention** (probed 2026-08-13): `` `…` `` is
the existing `PatternLit` token (`ck_lex/src/syntax_kind.rs:157`, scanned raw by
`scan_pattern_lit`, **no escape table**), already the spelling of every live
`pattern` in `LiteralDSL.ck:135-137` and `Types.ck`, and it types against a
`String<N>` newtype exactly as `Production` needs. A double-quoted `String` does
carry most production bodies verbatim — but `"` closes the string, and the escape
table refuses glyphs the grammar may legitimately use (`"<d: \d+>"` → **E0004**),
which under §3.1 (the token vocabulary IS the set of `Tok(…)` spellings) would put
a filter in front of the DSL. Raw keeps source text ≡ DSL text: one reading, no
escape-bug class.

Surface spelling (inside a backtick `Production`), echoing `LiteralDSL.ck:73-83`:

```
'record'  '{'  ':'                → Tok      (quoted exact token)
ident  int_lit  char_lit  glyph   → Class    (bareword token class)
a b                               → Seq      (juxtaposition)
a | b                             → Alt      (ORDERED choice: first arm wins)
p{k}  p{k,m}                      → Rep      (every repetition carries a max)
p sep ',' max N                   → Sep      (bounded separated list)
p?                                → Opt
<prod>                            → Ref      (bareword production name)
<name: p>                         → Cap
( … )                             → grouping — desugars to Seq; NO node
```

**`Sep` is its own form, added 2026-08-13.** It was surface with no variant: the
`sep '…' max N` spelling lowered to *nothing* in the closed set, so the engine
had no place to put the separator, the arity, or the trailing-separator rule
(and trailing separators are probe-accepted everywhere — `Grammar.ckx`'s own
`data` declarations use them). `LiteralDSL.ck:95`'s `Sep(Form, Char)` is the
precedent one rung down; up here the separator is a token spelling, so it is
`Sep(GForm, String<4>, u16, u16, Bool)`. The G1 arch pin moved in the same
commit.

**Grouping desugars; it is not a node.** Six productions use `( … )`, and the
row above is what makes the closed-set gate check against a DOCUMENTED
vocabulary rather than against an undocumented habit.

### 2c. The productions — the whole declaration and statement surface

**Stage 1b widened this set from 8 productions to 66 (2026-08-13); Stage 1c
revised it to 78 and made it DERIVE (2026-08-13).** The 1b reason was §3.1's
law, not appetite: if the keyword vocabulary is *derived* from the `Tok(…)`
spellings, then a production set covering only `record` / `data` / tuples
derives a 6-keyword language, and the other 36 keywords the lexer emits have no
owner.

The 1c reason was that accounting for a keyword is not the same as deriving a
program. Three adversarial reviews (corpus, Rust-internals, formal lenses)
measured the 66-production set against what the corpus actually writes and found
that **18 of the 66 were unreachable from `source_file`** — seven keywords and
ten glyphs had no owner *except* dead surface — that four declared depths did
not compose, and that the type rung was one production one form wide, which made
100 or-union sites, 1085 qualified-path sites and 526 literal type arguments
underivable. The revision is shaped by that measurement:

- **the type rung became a rung.** `type_expr` is now the or-union entry
  (`<members: type_atom sep 'or' max 32>`), over `type_atom = fn_ty |
  named_tuple_ty | type_path`, with `type_path` carrying `::` steps and
  `type_args` ranging over `generic_arg` — which admits a type, a const-generic
  VALUE (`String<sa + sb>`, live stdlib), and the `_` a `where` bound writes.
- **the declaration forms completed.** `record`/`data` take generics; a `field`
  takes a default; `trait`/`impl` take `const` members; `newtype` has its three
  real bodies (`= base`, the `{ attrs }` LEAF form, composes-only); `fn_body`'s
  floor arm is the real `= intrinsic.<op>(args)` rather than the parser's
  recovery form; `operator_decl` carries its attribute block, signature and
  body; `effect` carries its `test { }` mock; an actor carries `state { }` and
  its mock; `const_decl` carries its mandatory `;`.
- **`p+ max N` became `{0,N}` wherever zero is legal** — the empty block
  (34 corpus sites, including `Operators.ck`'s own `&&`/`||` bodies), the
  header-only unit, the empty `trait`/`impl`/`effect`/`actor`/`test` body.
- **`decl` lost `module_header` and `let_stmt`.** Both are E0013 at top level
  (cell `grammar_top_level_binding_is_not_a_declaration`); they existed only to
  give `mod` and `let` a mentioning production. `mod` now earns its keyword
  through `source_file`'s header and `let` through `stmt`.
- **the left-recursive forms left the CF grammar.** `with_expr`, `range_expr`,
  `type_test` and `member_access` all began `<x: expr>`, which is left recursion
  — the one thing §2e's regularity claim cannot survive. They are respelled as
  the PRATT rung: infix and postfix TAILS applied by the precedence engine to a
  left operand it already has. What that costs `Operators.ck` is §8's
  [PROPOSED] table, not this slice's edit.

Three properties now hold as gates rather than as claims — reachability, bound
composition, and ordered-choice decidability (§2e). `Grammar.ckx` is the source
of truth for the spellings and the bounds.

`Grammar.ckx` is the source of truth for the spellings and the bounds; the
shapes worth restating here are the ones that changed a design position:

- **the start symbol** — `source_file = <header: module_header> <decls: decl+
  max 512>`, and `decl` is the 14-way alternation `GForm::Alt`'s width was
  seeded from. The grammar now has a root.
- **a second measured cycle** — `block` ↔ `stmt`, the STATEMENT rung, beside
  `type_expr` ↔ `type_args`, the TYPE rung. Its fixpoint is M11, the corpus's
  own brace nesting (21 activations), measured exactly as M1 is.
- **two Stage-5 seams, not one** — `expr` and now `pattern`. A pattern is the
  binder side of an expression (`ConsPattern ::= PathExpr …`), so the two arrive
  in the same stage or not at all.
- **the else-if chain is a REPETITION, not recursion** — `if_expr` referencing
  itself would open a third cycle with no corpus fixpoint, and the language
  bounds every repetition anyway: `<chain: else_if{0,16}>`.
- **`glyph` is a sixth token class.** An operator glyph is `Operators.ck`'s
  content, so the grammar names the CLASS and never its members — the sibling of
  `ClaimedLit`, whose membership `Types.ck`'s `Literal<T>` claims declare.
  Declaring a new operator therefore still edits one file.

The three productions Stage 1 opened with, unchanged in spirit:

```
// ── the Field primitive: a PRODUCTION, not a literal claim ──────────────────
// [CONFIRMED — owner, 2026-08-13, P1] A field's type is a type expression —
// recursive — and LiteralDSL.ck:15-19 forbids recursion by charter, so Field
// cannot be a Literal-style claim without smuggling CF structure into the
// regular layer. It is a production; its CAPTURED VALUE is an ordinary CkLang
// record (§2d): (| name: String<32>, ty: TypeRef |). That record is THE Field
// plan_sizes.md folds over.
const field: Production<16> = `<name: ident> ':' <ty: type_expr>`;

// ── type expressions — the recursive heart, bound declared ──────────────────
const type_expr: Production<14> = `<head: ident> <args: type_args>?`;
const type_args: Production<12> = `'<' <items: type_expr sep ',' max 8> '>'`;

// ── record ──────────────────────────────────────────────────────────────────
const record_decl: Production<18> =
  `'record' <name: ident> '{' <fields: field sep ',' max 64> '}'`;

// ── the tuple discipline ([docs/values.md](docs/values.md)) — three forms, three homes ─
// 1. `Tuple<u8, usize>`  — the unnamed tuple TYPE: just a type_expr; no production.
// 2. named tuple TYPE — record-like, sealed (never usable in a trait):
const named_tuple_ty: Production<18> = `'(|' <fields: field sep ',' max 16> '|)'`;
// 3. tuple LITERAL — expression position (Stage 5 owns expressions):
const tuple_lit: Production<40> = `'(|' <items: expr sep ',' max 16> '|)'`;

// ── data: a union of records, and the sugar is SPELLED HERE ─────────────────
const variant:   Production<16> = `<name: ident> ( '(' <payload: type_expr sep ',' max 8> ')' )?`;
const data_decl: Production<18> =
  `'data' <name: ident> '{' <cases: variant sep ',' max 32> '}'`;
```

The depths above are the MEASURED ones (§2e's rule: twice the production's
activation count over the corpus); the placeholders this section first carried
were written before anything was measured. `Grammar.ckx` carries each number's
citation on its own line and `tests/grammar_stage1.rs` re-derives the floor on
every run, so the two cannot drift.

and the desugar — the "records + or-unions (`data` is sugar)" law, today known
only to Rust, written as a `from_syntax` body:

```
impl Syntax<UnionDecl> {
  const production: Production<8> = data_decl
  // each case IS a record; the data IS the or-union of them. ck_parser never
  // learns this again.
  fn from_syntax(caps: Captures) -> UnionDecl =
    UnionDecl { name: caps.name, cases: /* fold caps.cases → RecordDecl list */ }
}
```

### 2d. Capture typing — the synthesis table, one rung up

`LiteralDSL.ck:99-113` types literal captures by shape. Productions generalize
the same closed table:

**[RULED — owner, 2026-08-13: captures are SPANS, not inline records.]** A
captured node is represented as a span / index into the source — the CST's
existing span-keyed model — and recursion lives *behind* the span. That ruling
decides the table's shape, so the table is written against it:

| capture's shape | `caps.name` : type |
|---|---|
| `Tok` / `Class` | `TokenSpan` — an `(offset, len)` into the source |
| `Seq(a b …)` | the CONCATENATION of a's, b's … fields |
| `Alt(a \| b \| …)` | the UNION of the arms' records **plus a discriminator** naming which arm matched |
| `Ref(p)` | a **node handle** — a span-keyed index to p's node. NOT p's record inlined |
| `Rep(p, k, m)` / `Sep(p, …, N)` | `List<handle, N>` |
| `Opt(p)` | `Option<handle>` |
| `Ref(expr)` / `Ref(pattern)` | the opaque `ExprNode` handle — the Stage-5 seam has no synthesized record until Stage 5 |

The first table had only four of these rows, which left **eight productions
untypable** — every `Alt`, including the 12-way `decl` — and gave a `Ref` into
the Stage-5 seam no type at all. The `Alt` row is the one that needed spelling
out: an alternation's record is not one arm's, so it carries a discriminator,
and `from_syntax` matches on it. That is how the `data`-is-sugar body of §2c
reads its captures.

So `record_decl`'s synthesized record is
`(| name: TokenSpan, fields: List<FieldHandle, 64> |)` — **a record's fields are
a bounded CkLang list**, and the bound is the grammar's own `max 64`, not a
magic capacity: it is declared language content, visible, corpus-seeded,
ratchetable.

**Why the span ruling settles the footprint (the ▲ question, now closed).** With
a handle at every `Ref`, one production's capture record is a fixed number of
spans plus at most one bounded list of handles — **a small constant per
production**, computable from the production alone. The mutual recursion that
would otherwise have made `TypeExpr` `arity^depth` slots wide, and multiplied it
by 64 inside `record_decl`, does not exist: nothing is inlined through a `Ref`.
So the two footprints are both numbers, and they are independent —
`Production<depth>` is the parser's STACK reservation (§2e), and the node arena
is `Σ over nodes × (that constant)`, bounded by the source length the unit
declares. Neither is "and then it depends."

**Still open: `Syntax<T>`'s own depth.** `const production: Production<16>` can
claim only 4 of the 78 productions — every other declared depth is larger. The
trait must either parameterize the depth or drop it from the signature.

### 2e. The bound, and what it buys — the formal insight

**[CONFIRMED — owner, 2026-08-13, P2]** Bounds are **per-production**,
`rec<N>`-style, written in the type (`Production<16>`), seeded empirically from
the corpus maximum nesting depth and ratcheted like every other threshold.

Stage 1 made the seeding a rule rather than a taste, because the numbers §2c
carries above were written before anything was measured: a production's `depth`
is the maximum number of production ACTIVATIONS the engine's stack ever carries
while parsing an instance of it — itself plus everything it transitively `Ref`s,
a recursive cycle unrolled to the multiplicity the corpus exhibits — and the
declared bound is exactly **twice** that measurement. `Grammar.ckx` cites the
measured number on every bound's own line, and `ck_driver/tests/grammar_stage1.rs`
recomputes the corpus on every run, so a bound below its floor fails the suite.
Two of §2's proposed numbers did not survive that: `Alt(List<GForm, 8>)` is too
narrow for the 15 distinct top-level declaration keywords the corpus already
uses (the alternation Stage 3's `decl = record_decl | data_decl | …` must carry),
and the per-production depths were uniformly under their activation counts.
The `max N` widths all survived.

**The claim, restated correctly (2026-08-13, formal review).** The old wording —
"a context-free grammar with declared depth bounds is formally a REGULAR
language" — is true of the *language* and says nothing about the *engine*, which
is what the plan actually needs. Bounding the depth does collapse the pushdown
automaton to a finite automaton whose stack is a fixed reservation of
`depth × frame_size`; it does **not**, on its own, give a parser that runs in
bounded work with no trail. Four conditions do, and each is now a gate rather
than a sentence:

1. **Ordered choice.** `Alt` is first-arm-wins, not "some arm matches". A
   backtracking reading of `Alt` needs an unbounded trail, which is a heap
   wearing another name (CLAUDEv2 §1). Gate: `G-O`
   (`grammar_structure.rs::every_alternation_is_decidable_or_declares_its_lookahead`)
   — every alternation is separable by ONE token, or the production declares the
   lookahead rule that separates it, and that rule is what Stage 2's engine
   implements. Nine productions declare one; the rest are LL(1).
2. **No left recursion.** A production beginning with a `Ref` back into its own
   component does not terminate under ordered choice at any declared depth. Four
   productions had it (`with_expr`, `range_expr`, `type_test`, `member_access`);
   they are now the PRATT rung of §2c, spelled as tails.
3. **Bounds that compose.** `depth(p) >= 1 + depth(q)` across the condensation,
   and ONE shared depth inside a recursive component — a cycle has one fixpoint.
   Gate: `G-C` (`declared_depths_compose`). Four live violations existed before
   it landed, including a `stmt<40>` that referenced a `match_expr<44>`.
4. **A start symbol that derives the set.** Gate: `G-R`
   (`every_production_is_reachable_from_the_start_symbol`), with the two
   non-`Ref` entry rungs allow-listed by reason.

The activation count itself is now DERIVED from the grammar's own reference
graph rather than assigned: an acyclic production costs `1 + max(refs)`, and a
recursive component of `k` productions costs `k × (nesting + 1) + exit` — within
one nesting level the engine activates each member at most once. The declared
bound is exactly twice that, checked as an **equality**, because a law that the
file obeys for none of its lines is decoration.

Exceeding the bound remains a **diagnostic** (the parser's
`IterationBound::Exceeded` sibling), never a stack overflow. The parser's own
memory footprint is therefore a *number computed from the grammar* — bounded-
everything applied to parsing itself, the exact property `LiteralDSL.ck:19`
claims for lexing and the exact property the language demands of every program.

**Two declared items the engine must implement, recorded here so Stage 2 does
not have to rediscover them:**

- **the `>>` split.** The lexer's longest match produces `>>`, and a type
  argument list may need to close two levels with it. The rule is declared:
  longest match, WITH a split-on-demand affordance — a `>` may close from within
  a `>>` in a type-close position. `ck_parser/src/angle.rs` is the IST mechanism
  this replaces.
- **the statement/expression boundary.** `stmt`'s trailing `<value: expr> ';'`
  arm and its block-opening arms are separated by the SELF-TERMINATING BLOCK
  rule (`BlockExprStmt`): a `{ … }` closes the statement without a `;`. That is
  the disambiguator, it is expressible in the deterministic class, and it is
  written into `stmt`'s `DECLARED_LOOKAHEAD` row.

---

## 3. The pipeline, stage by stage

The front end in execution order, what each stage does under this plan, and
what moves.

### 3.1 Lexing — already content-driven; the token vocabulary joined it. **LANDED 2026-08-13.**

The lexer stays the generic bounded-regular engine over `LiteralDSL.ck`: world-
type literals are claims, the matcher is CkLang (`LiteralDSL.ck:140-511`,
interpreted by `ck_types::bounded_eval`), memoized per stdlib fingerprint
(`src/rust/crates/ck_driver/src/matcher_eval.rs`, `MEMO_CAPACITY = 2`).

What changed: **the keyword and punctuation vocabulary is derived content.** The
token set is *derived from `Grammar.ckx`*: the closed set of `Tok(…)` spellings
across all productions IS the keyword/punctuation list. No keyword exists that no
production mentions. That sentence is now a gate, not a plan
(`grammar_stage1.rs::derived_keyword_vocabulary_reconciles_with_the_lexer` and
`…derived_glyph_vocabulary_reconciles_with_the_lexer`), error-level, both
directions, red-proofed all four ways.

**The measured vocabulary, and how it reconciled:**

| set | size | owner |
|---|---|---|
| keywords | **42** | `Grammar.ckx` alone — every one mentioned by exactly the production that uses it |
| glyphs | **40** | `Grammar.ckx` (21 structural) ∪ `Operators.ck` (21 operator symbols); `<` and `>` are the two both declare |

**The set is computed over the REACHABLE closure, not over the file
(2026-08-13).** That is a correction, not a refinement: seven keywords (`Fn`,
`not`, `seed`, `state`, `with`, `true`, `false`) and ten glyphs (`(|`, `|)`,
`.`, `..`, `..=`, `::`, `=>`, `[`, `]`, `_`) were mentioned ONLY by productions
`source_file` could not reach, so the completeness gate was green over surface
the grammar could not derive. After the §2c revision each of those has a
reachable owner or sits in one of the two declared entry rungs, whose
productions are accounted for by name and reason.

**The token-CLASS half reconciles too (`G-T`).** `data TokenClass` is checked
against every `…Lit` variant of `ck_lex`'s `SyntaxKind`. Two were missing:
`CharLit`, and — sharply — `PatternLit`, which is the token every `Production`
in `Grammar.ckx` *is*. Until it landed, the grammar could not tokenize its own
source.

Three findings came out of the reconciliation, none of them silently fixed:

1. **The glyph table is not one table.** `scan_punct_or_error` holds 38 of the
   40; `/` is dispatched by `scan_slash_or_comment` (it must first rule out the
   three comment forms) and `_` by `scan_underscore_or_ident` (a lone `_` is the
   wildcard token). The reader names both explicitly rather than deriving them,
   because a reader that saw only the match would let the grammar drop two
   glyphs. The scattering IS debt #48.
2. **`and` / `or` / `not` / `is` are word operators with no `Operators.ck` row.**
   They are held as parser mechanism (`ck_parser/src/expr.rs:175-182` — "NOT
   operators; absent from `Operators.ck`"), so the grammar is where they become
   content: `union_ty`, `where_clause`, `type_test`, `type_pred`.
3. **`true` / `false` are lexed as KEYWORDS, not as a `Literal<Bool>` claim** —
   the one literal form the claim vocabulary does not reach. `bool_lit` is the
   production that owns them.

**The terminal layer joined too.** `Grammar.ckx` now declares one
`const … : Terminal` per token class, giving each terminal its corpus-measured
width, the `LiteralDSL.ck` character classes its characters come from, the
residue no closed class carries, and the content unit that declares its
membership. `ident`'s declared character set is proven EQUAL to `ck_lex`'s
`is_ident_continue`, both directions.

That last gate exposed the sharpest finding of the slice, pinned by
`grammar_terminal_names_a_private_literal_dsl_class`: **`LiteralDSL.ck` has no
header, so its closed class vocabulary is E0302 private.** The layering law says
the CF rung composes the regular rung's classes, and the language cannot express
that composition today — everything else in the probe resolves (the TYPE
`CharClass`, `Size`, `Char`, the record, the list literals); only naming
`LiteralDSL::alpha` fails. The identifier rule is likewise still Rust, and
cannot move down as written, because `LiteralDSL.ck:90`'s `Alt` is single-CHAR
with no grouping, so `alpha | '_'` is outside the regular rung's closed form set.

**Debt #48 stays open, deliberately.** This slice RECONCILES with `ck_lex`'s
tables; it does not replace them. No lexer Rust was touched. Replacing the
tables — the lexer reading its vocabulary out of `Grammar.ckx` instead of a
`match` — is Stage 2+ work, and the gate is what keeps the two from drifting in
the meantime.

### 3.2 Parsing — a generic bounded-CF engine over compiled tables

The engine reads `Grammar.ckx`, compiles the productions to tables **once per
stdlib fingerprint** (the `matcher_eval.rs` memo is the precedent — the grammar
is not walked per token), and parses with the fixed `depth × frame` stack of
§2e. It contains **no keyword, no production name, no declaration kind** — the
same three-word job description the literals plan gave the lexer: match, fold,
report.

- The CST it produces is span-keyed and unchanged in shape — Stage 2's differ
  depends on that.
- Expressions keep the Pratt/precedence-climbing engine whose table is already
  `Operators.ck` content (`ck_parser/src/operator_table.rs`; [docs/operators.md](docs/operators.md)) —
  the expression half of "grammar as content" has been running for weeks.
- Diagnostics, positions, recovery stay Rust: mechanism.

### 3.3 Type checking — synthesis-only; the checker compares, it does not search

Manifest typing means every type is visible in the syntax. Checking is
therefore **synthesis + comparison**, never inference: synthesize a type
bottom-up from each expression (literals bucket by the widening law, calls take
their declared signature, turbofish is the universal pin where a type parameter
cannot be synthesized), then compare against the declared type at every binder.
There is no unification variable anywhere — nothing is "solved for."

New checker surface from this plan: the **capture-record synthesis** of §2d
(the `Captures` law `LiteralDSL.ck:39-41` already declares for literals,
generalized to productions), and typing `from_syntax` bodies against it.

### 3.4 Validation — discharging what the grammar declared

The checks that make the bounds real, all compile-time, all diagnostics:

- **bound discharge** — every `Rep` max, every `Production<depth>`, every
  `while<N>`/`rec<N>` in `from_syntax` bodies: exceeded ⇒ diagnostic, never a
  runtime event;
- **closed-set membership** — grammar forms (§2b), char classes, the
  `intrinsic.<op>` registry, the leaf set: each pinned by an arch-test;
- **the tuple discipline** — the three forms of [docs/values.md](docs/values.md) never
  conflated (named tuple type refused in trait position, etc.);
- exhaustiveness, E-coded refusals, capability cells for each `(law, position)`.

### 3.5 Resolution — THE THESIS: manifest typing leaves almost nothing to resolve

In an inference language, resolution and typing are entangled: what a name means
can depend on a type discovered three constraints later. **In a manifest-typed
language resolution degenerates to name→declaration binding.** Every binder is
annotated; every call names its target; every generic is pinned at the use site
or synthesized locally. Nothing global, nothing iterative, no constraint store.

What actually remains, measured against `ck_resolve` today (5,937 lines total,
wc 2026-08-13):

| job | where today | nature |
|---|---|---|
| module-qualified path lookup | `paths.rs` (578 L) | table lookup |
| shadowing order (local → module → ambient) | `bodies/mod.rs` (761 L; the ambient-`sizeof` fallback :674-684 is the worked example) | ordered probes |
| trait-impl coherence selection | `trait_call.rs` — **77 lines** | keyed lookup |
| same-name aliasing | `same_name_alias.rs` (296 L) | table |
| decl graph / linking | `graph.rs` (428 L), `link.rs` (584 L) | bookkeeping |
| effects | `effects.rs` (422 L) | annotation flow |

The kernel that deserves the name "resolution" — binding a name to a
declaration — is a few hundred lines, and `trait_call.rs` at 77 lines is the
proof-by-existence: coherence selection in a manifest language is a lookup, not
a search. The rest of the crate is lowering (`lower/`) and bookkeeping. This
plan shrinks the kernel further: when the *production* is content, the CST
arrives already knowing its declaration kind, so classification code in
resolution retires with the Rust decl parsers.

One live hazard this section inherits: **`T::M` is half-built.** The
sum-variant half works (`src/rust/crates/ck_types/src/lift.rs:171-186`,
`resolve_variant_type_path`, called from :217); the record-field half does not
exist, and the parser accepts `Person::Name` then lifts it **silently to
`Ty::Unknown`** (lift.rs:224-231). A capability cell pinning that behavior lands
in Stage 0, before anything moves.

### 3.6 Size calculation — the handoff

**[PROPOSED — owner to confirm, P4] Sizes are NOT computed during parsing.**
The parser's contribution is the *enumerable structure*; the Σ is const-folded
**post-resolution**. The reason is layering: `String<12>.size` needs `Char`'s
width and a fold of `sizeof::<Char>() * 12` — resolved names, selected impls.
Computing that mid-parse would force name resolution into the parser, growing
the engine, which is the exact drift this plan exists to kill. The pipeline is:

```
parse (fields enumerable, §4)  →  resolve (names bound)  →  const-eval folds Σ
```

The fold itself, the adorned/structural split, the `bits`/`size` law, and the
death list are **[plan_sizes.md](plan_sizes.md)**'s — not restated here. Its
Stage 0–2 run in parallel today; only its structural Σ waits on this plan's
Stage 4.

---

## 4. Stage 4 designed: the component construct

**[PROPOSED — owner to confirm]** — the deliverable `plan_sizes.md` resumes on.

**Where the fields live:** on the type's **attribute record** — the same record
`plan_sizes.md` §1.3 reads `u64.size` from. A record/data/tuple type gains one
synthesized member:

```
Person.fields   : List<Field, 64>        // 64 = record_decl's own `max 64` (§2c)
Field           = (| name: String<32>, ty: TypeRef |)
```

- The **bound is the grammar's bound** — the `max 64` in `record_decl` is the
  same number that types the list. One declared constant, two jobs, ratcheted in
  one place. No magic capacity: it is language content, not a runtime limit.
- `TypeRef` is a **const-only value denoting a type** — inhabited exclusively at
  compile time by the const evaluator, the way `Region` is "an ordinary record
  Value" to `bounded_eval` (`Floor.ck`'s `address_at` precedent). `.` on it
  reaches the type's attribute record, so `f.ty.size` reads the referenced
  type's size — the `plan_sizes.md` §1.3 surface, unchanged.

**The enumeration surface** is an ordinary bounded fold, and the structural size
law is written **once**, not per record:

```
// the ONE structural law — a product is the Σ of its components:
fn record_size(fields: List<Field, 64>) -> usize {
  let mut acc: usize = 0::usize;
  // [..rest] aliasing per docs/stdlib.md; N is a maximum
  ...fold: acc with mut acc + f.ty.size...
  acc
}
```

A sum's `max(cases) + tag` is the same shape over `UnionDecl.cases`. Nobody
hand-writes a per-type size; the compiler synthesizes nothing; the law is `.ck`
source folding over `.ck` data.

**The open point inside this proposal** (§8, D6): whether `TypeRef` is
admissible as a const-only value type, or whether the structural Σ stays the one
generic Rust fold until it is. Either answer keeps `plan_sizes.md` unblocked —
the fields are enumerable both ways — but the first makes the law CkLang on day
one.

---

## 5. What Rust keeps — and why that is not a violation

**[PROPOSED — owner to confirm, P3] The generic engine stays Rust,** exactly as
the lexer's engine did: **match, fold, report.** A bounded-CF table walker, the
span-keyed CST, diagnostics, recovery. No keyword, no production name, no
declaration kind, no per-form arm keyed by name.

Say it explicitly, because "pure CkLang for our parsing" can be misread: **"the
compiler compiles; CkLang runs itself."** The floor-drift lock has never
demanded that the *compiler* be CkLang — it demands that no Rust runs *in the
binary* and that Rust holds mechanism while CkLang holds content. A self-hosted
parser (a CkLang program parsing CkLang, compiled by itself) is a real future —
`LiteralDSL.ck:148` already names its own "self-host seam" — but reaching for it
now is premature: it adds a bootstrap problem to the largest slice ever
attempted while delivering nothing the content/mechanism split doesn't. Named
and rejected for this plan. The self-host seam stays a seam.

---

## 6. Staging

Deliberately not a big-bang rewrite. Every stage lands capability cells
(`tests/capability/`; `CELL_COUNT` is the machine-checked tally, never prose) —
the matrix is how the next agent learns
what parses without re-probing.

**Stage 0 — the pin.** The corpus is the grammar's specification. Dump and
commit the CST for every corpus file; byte-identical reproduction is the
acceptance test for every stage. The 306 `.cktest` files (lex 24 · parser 104 ·
resolve 21 · types 157) stay green throughout. Plus: the capability cell for the
`T::M` silent-`Unknown` hazard (§3.5), pinned before anything moves.

**Stage 1 — the DSL and BOTH closed-set pins. LANDED 2026-08-13.**
`tests/corpus/stdlib/Grammar.ckx` written (§2): the form set, the claim
vocabulary, the productions, the per-production bounds seeded from measured
corpus depth — every bound citing, on its own line, the measurement it came
from. Both arch-tests built (`tests/architecture/grammar.rs`): **G1** pins
`GForm`, `TokenClass` and the production set closed, **G2** pins `LiteralDSL`'s
`Form`, `Marker` and `CharClass` sets closed — the pin §2b noted was missing for
either DSL. No engine. The harness (`tests/grammar_stage1.rs`) validates the
file against the corpus three ways: the `.ckx` extension is proven inert (an
adversarial unparseable `.ckx` dropped into a stdlib copy must leave the closure
clean), every production is spelled in the closed §2b vocabulary with no
dangling reference and no unbounded repetition, and every declared bound is
re-checked against the corpus measured on that run. Five capability cells record
the distance between the file (SOLL) and the compiler (IST) — §2e and D8 above
carry what they found.

**Stage 1b — the terminal layer and the derived vocabulary. LANDED
2026-08-13,** ruling D7 by owner instruction. `Grammar.ckx` becomes an ACTUAL
grammar: a start symbol, **66 productions** covering the whole declaration and
statement surface (§2c), a TERMINAL LAYER declaring the alphabet over
`LiteralDSL.ck`'s closed character classes, and a keyword/glyph vocabulary that
is DERIVED from the `Tok(…)` spellings rather than authored — **42 keywords and
40 glyphs, reconciled with `ck_lex` both ways** (§3.1). The Stage-1 harness grows
from three gates to five: the two reconciliations and the terminal-layer checks.
G1 grows a fourth pinned set (the terminals) and `TokenClass` grows `Glyph`; the
seeding table becomes two-directional, so a bound no measurement seeds now fails;
eleven new corpus measurements (M11–M21) back the new bounds; and the surface
scanner learns the documented `p+ max N` form it had been silently refusing and
folds `{k,m}` upper bounds into the same ratchet. A sixth capability cell records
the sharpest finding — `LiteralDSL.ck`'s class vocabulary is private (§3.1).

**Stage 1c — the grammar becomes a grammar. LANDED 2026-08-13.** Three
adversarial reviews measured the 1b file against the corpus; the revision that
followed is §2c, and the gates that prove it are §2e's four conditions. The
production set moves 66 → **78** and the harness 9 gates → **15**, split across
two binaries (`grammar_stage1.rs` — what the file claims;
`grammar_structure.rs` — whether it derives). Four measurement defects were
fixed first, because a gate over a lying measurement proves nothing:

- the surface scanner **could not see `|`**, so `decl`'s 14-way ALTERNATION was
  being counted as a 14-wide `Seq` — and that miscount was the seed justifying
  `GForm::Seq`'s bound. `Alt` is now seeded from the widest real alternation.
- `strip_comments` cut at any `//`, **including one inside a string or a
  backtick production** — a truncation with no diagnostic.
- `blank_literals` read `"""…"""` **module prose as source** (43 corpus files
  carry one; `ProseBlock` is a real lexer token). English prose was being fed to
  every structural measurement, which is where `and`, `in`, `is`, `return`,
  `seed`, `state` and `with` came from when the corpus was asked what opens a
  declaration.
- every measurement site named a FILE with no line, so the header's citations
  could not be checked and had rotted (M5 pointed at a comment). Sites are
  machine-produced `path:line` now, and the whole 25-row header table is
  reconciled against the corpus on every run (`G-M`).

Two Rust-held content items also left: `DECL_KEYWORDS` (a hand-kept Rust array
answering "what opens a CkLang declaration") is now derived from `decl`'s FIRST
set, and the four hard-coded production names in the frame arithmetic are gone —
recursive components are found by Tarjan and seeded by measurement.

**Stage 2 — the engine, in parallel.** The generic bounded-CF engine compiles
`Grammar.ckx` to tables (fingerprint-memoized, §3.2) and runs **alongside** the
Rust parser over the whole corpus; a differ compares CSTs. Neither replaces the
other until the differ is clean. This is the reversibility mechanism: up to
Stage 3, backing out is deleting the new engine.

> **Stage 2's ENTRY ACCEPTANCE — the full derivation gate.** Stage 1's
> `decl_first_set_covers_the_corpus` is an approximation: it proves the grammar
> ADMITS every keyword the corpus opens a top-level item with, not that it
> DERIVES the declaration that follows. The real gate — parse every corpus
> declaration from `Grammar.ckx` and compare against the Rust parser's CST —
> needs the engine, and it is the first thing the engine is pointed at, before
> any Rust parser retires. Recorded here so it is not rediscovered as a
> surprise.

**Stage 3 — declarations move.** `record` / tuple / `data` / the rest of the
declaration forms parse from `Grammar.ckx`; `data` desugars via `from_syntax`
(§2c). The seven Rust decl parsers (1,929 L, §1) retire. The differ gate from
Stage 2 is the acceptance test.

**Stage 4 — the component construct (§4).** `T.fields` lands; the record-field
half of `T::M` lands as a production-backed projection, closing the
silent-`Unknown` hazard. **This is the deliverable `plan_sizes.md` resumes on**,
and D6's ruling (owner, 2026-08-13 — `TypeRef` admitted) means it lands with the
structural Σ **as CkLang**, not as an interim generic Rust fold: §4's
`record_size(fields: List<Field, 64>)` is the shipped law. The only Σ still
waiting on a later stage is the function frame / call-stack one, which needs
Stage 5's expression grammar (P5).

**Stage 5 — expressions.** The expression grammar joins `Grammar.ckx` (the Pratt
table already lives in `Operators.ck`; this stage moves the remaining expression
*forms*). **[PROPOSED — owner to confirm, P5] Stage 5 is REQUIRED for the
end-state, not optional:** the owner's goal includes function frame and full
call-stack sizes, and a function's locals and call graph are enumerable only
when its *body* is grammar data. Interim rule until then: function/call-stack Σ
is **one generic Rust fold over HIR** — legal under the one-generic-law clause,
no per-name arms — replaced by CkLang when Stage 5 lands. Type/module sizes do
not wait: they are whole at Stage 4.

---

## 7. Risks, named

- **Largest slice discussed.** It touches the entire front end. Stage 2's
  parallel-differ is the containment: reversible at every point before Stage 3.
- **Capture-record synthesis is new checker surface** (§2d/§3.3). It
  generalizes a law `LiteralDSL.ck:39-41` declares for literals; how much of
  that law is implemented vs declared is (unverified — probe before relying).
  Budget Stage 1 time for the probe and its cells.
- **Performance.** The parser runs on every file of every compile. Tables are
  compiled once per stdlib fingerprint (`matcher_eval.rs` precedent) — never
  interpreted per token. Measure at Stage 2 with the differ already running.
- **The grammar's `max N` bounds look like magic numbers.** They are not
  runtime capacities — they are declared language limits, in content, visible,
  corpus-seeded and ratcheted (the same standing as `String<256>` in `Pattern`).
  But the *seeding* discipline is the defense: every bound cites the measured
  corpus maximum it started from, or it is indistinguishable from a magic 64.
- **Bootstrap temptation.** §5 names and rejects premature self-hosting. The
  tell: any proposal in which the parser must exist to build the parser.

---

## 8. Decisions needed (owner)

Confirmations of proposals adopted above, plus the genuinely open:

1. **P1 — the Field primitive is a production** (§2c), captured as an ordinary
   record; NOT a `Literal`-style claim (recursion charter).
   **[CONFIRMED — owner, 2026-08-13]**, by ordering §2 written.
2. **P2 — per-production `rec<N>`-style depth bounds** in the `Production<depth>`
   type, corpus-seeded, ratcheted (§2e). Alternative: one global grammar depth.
   **[CONFIRMED — owner, 2026-08-13]**, by ordering §2 written; the seeding rule
   and its gate are in §2e.
3. **P3 — CONFIRMED (owner, 2026-08-13):** the engine stays Rust
   (content-free); self-hosting deferred to the named seam (§5).
4. **P4 — AMENDED (owner, 2026-08-13):** sizes fold post-resolution (§3.6),
   EXCEPT literals and literal expressions MAY size-resolve during parsing
   — "the more we can do in a single parse the less runs we need, the
   faster our compiler will be."
5. **P5 — GATED ON STACK (owner, 2026-08-13):** the call-stack model lands
   first — [plan_call_stack.md](plan_call_stack.md). Interim generic HIR
   fold stays sanctioned meanwhile (§6).
6. **D6 — `TypeRef` admissibility** (§4).
   **[RULED — owner, 2026-08-13: YES.]** `TypeRef` is admitted as a **const-only
   type-denoting value**, inhabited exclusively at compile time by the const
   evaluator (the `Region`-as-ordinary-record precedent). §4's design stands as
   written, and the structural Σ is **CkLang on day one** — no interim generic
   Rust fold for type/module sizes. `T.fields : List<Field, 64>` and
   `f.ty.size` are the surface; Stage 4 and `plan_sizes.md`'s structural Σ are
   ungated by this ruling.
7. **D7 — token-vocabulary migration timing** (§3.1).
   **[RULED — owner, 2026-08-13]**: *"The Grammar.ckx is missing: keywords,
   identifier definitions, etc. LiteralDSL contains those — alpha, numeric, etc.
   Grammar.ckx needs to be an ACTUAL grammar."* The vocabulary lands **in this
   plan, in Stage 1b, now** — not a follow-up slice. It is DERIVED (no authored
   keyword list exists anywhere in the file) and reconciled with `ck_lex` in both
   directions by an error-level gate. **Debt #48 is NOT closed by this ruling**:
   the slice reconciles with the lexer's tables and touches no lexer Rust;
   replacing them is Stage 2+. §3.1 carries the measured vocabulary, the three
   findings, and the terminal layer.
8. **D9 — the capture-record FOOTPRINT** (§2d).
   **[RULED — owner, 2026-08-13: SPANS.]** Captured nodes are represented as
   spans / indices into source — the CST's existing span-keyed model — **not**
   as inline recursive records. The question was raised because the inline
   reading makes a `TypeExpr` capture `arity^depth` slots wide and `record_decl`
   multiplies it by 64, leaving §1's "how much memory can this ever use" with no
   number. The span model removes the explosion at its root: nothing is inlined
   through a `Ref`, so one production's capture record is a fixed number of
   spans plus at most one bounded list of handles — a small constant, computable
   from the production alone. §2d's table is written against this ruling, and
   §2e's `Production<depth>` (the parser STACK) and the node arena are now two
   independent numbers rather than one number and one unknown.

9. **D10 — the Pratt-rung rows `Operators.ck` needs.** **[PROPOSED — owner to
   confirm; NO edit made to `Operators.ck` in Stage 1c.]** Four forms left the
   CF grammar as tails (§2c). What each needs on the operator side:

   | tail | spelling | what it needs |
   |---|---|---|
   | `member_tail` | `. <member: ident>` | a declared POSTFIX tier binding tighter than every infix row — today it is parser mechanism with no row |
   | `range_tail` | `( '..' \| '..=' ) <hi: expr>` | two infix rows. **Live defect it hides:** `RANGE_BP = 37` is a hard-coded binding power in `ck_parser/src/expr.rs`, coupled to nothing in `Operators.ck` — change a neighbouring precedence there and the range silently reassociates |
   | `with_tail` | `'with' 'mut'? <update: expr>` | one infix row in the WORD-operator band, plus the `mut` modifier slot |
   | `type_test_tail` | `'is' 'not'? <ty: type_expr>` | one infix row whose right operand is a TYPE, not a value — the word-operator band again, and the reason `and`/`or`/`not`/`is` are parser mechanism today (§3.1, finding 2) |

   **Second live defect to fix with them:** short-circuit `&&`/`||` are selected
   by scanning for a `bool` operand rather than by a declared row property, so a
   user operator on `bool` inherits short-circuiting it never asked for.

10. **D11 — `Operators.ck` exists in two copies with a declared divergence.**
    **[FLAGGED, not fixed.]** The repo-root `Operators.ck` is the authored spec;
    `tests/corpus/stdlib/Operators.ck` is the loader-live copy `ck_parser`
    `include_str!`s, and its own header names one deliberate divergence in the
    `&&`/`||` bodies. §3.1's glyph union reconciles against the corpus copy only,
    so the authored file is unchecked content. The union needs ONE computed
    source. Flagged here rather than fixed: choosing which copy is canonical is
    an owner call, and it touches `ck_parser`.

11. **D8 — the `Syntax<T>` trait shape** (§2a): is `impl Syntax<UnionDecl>` the
   right claim form (mirroring `Literal<T>` FORM A), and is `from_syntax`'s
   foldable sublanguage the same one `from_literal` uses?
   **[CONFIRMED — owner, 2026-08-13]**, by ordering §2 written. It does not
   COMPILE, and the reason is a design collision Stage 2 owns rather than a
   defect to file: the literal-claim settler recognises a claim by an impl
   carrying `const` members — deliberately, so that no Rust code matches the
   trait NAME `Literal` — which makes `impl Syntax<T>` a literal claim as far as
   it can see (E0755, and capture synthesis then rewrites `from_syntax`'s
   parameter, E0751). Pinned by `grammar_syntax_claim_impl_is_read_as_a_literal_claim`
   and `grammar_trait_const_makes_any_impl_a_literal_claim`. Today exactly one
   trait in the language may carry a `const`; §2a needs a second, and the
   discriminator must stay name-free.
