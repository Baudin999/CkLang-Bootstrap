// LiteralDSL.ck — the grammar the "exotic" literals are written in.
//
// A world-type (`Color`, `Money`, `Geo`, `Date`, …) claims its literal syntax with a
// `Literal<T>` trait: markers + a `pattern` + a `from_literal` fold (see the claims in
// `Types.ck`). THIS file declares the `pattern` language itself — the closed, bounded-
// regular DSL those patterns are spelled in, plus the claim vocabulary (`Marker`,
// `Pattern`, `Captures`, the `Literal` trait).
//
// It is CONTENT, in CkLang. The Rust lexer is a GENERIC, content-free bounded-regular
// engine that reads this file and knows nothing about `Color` or `Money`
// (plan_literals §0 — "content in CkLang, a generic engine in Rust"; the floor-drift
// lock at the front end). The forbidden thing — a Rust `# → Color` map — never exists;
// what exists is this grammar + a `Types`-derived claim table (plan_literals §5).
//
// THE LINE (plan_literals §1): a literal is a REGULAR language — finite structure, no
// recursion, no nesting, linear scan, no backtracking. That boundary is why literals
// may live in the lexer at all; anything context-free is the PARSER's, a separate
// phase. So this DSL is EXACTLY as expressive as literals require and no more —
// bounded-everything applied to lexing itself.
//
// Target-state: a ROOT unit (like `Operators.ck`), always-linked and read by the
// bounded-regular engine built in plan.md slice 8. Owner decisions embodied here
// (2026-07-11): the built-in class set is `digit hex alpha alnum sign ws`; integer
// captures are `Int`; there is no whole-lexeme alternation, no recursion, no `*`.

mod LiteralDSL

// ═══════════════════════════════════════════════════════════════════════════
//  The claim vocabulary — a `newtype` claims a literal by composing `Literal<T>`.
//  FORM A (Types.ck): the claimed type is the trait PARAMETER (`Literal<Color>`);
//  there is ONE impl syntax, `impl Literal<T>` — no `impl … for …` anywhere.
// ═══════════════════════════════════════════════════════════════════════════

data    Marker   { Prefix(String), Suffix(String), Embedded(String) }   // a positioned trigger
newtype Pattern  = String<256>       // a bounded-regular grammar source (the backtick DSL below)

// `Captures` is NOT one fixed type: per claim, the checker SYNTHESIZES a structural
// record from the pattern's named captures (the capture-typing table below) and types
// `from_literal`'s parameter with it. Declared here as the trait's parameter slot; the
// concrete field shape is per-impl (e.g. `(| rgb: Int, a: Option<Int> |)` for Color).
newtype Captures = String            // placeholder slot; concrete shape synthesized per pattern

trait Literal<T> {
   const markers: List<Marker, 4>          // ≥1 lexically-unambiguous triggers
   const pattern: Pattern                  // the payload grammar (bounded regular, below)
   fn    from_literal(caps: Captures) -> T // captures → representation; foldable (plan_literals §5)
}

// ═══════════════════════════════════════════════════════════════════════════
//  Character classes — the closed built-in set. Each is a set of inclusive byte
//  ranges the engine matches ONE input char against. This is the CONTENT the engine
//  reads; there are NO user-defined classes (that would unbound the DSL). A new class
//  is a new `const` HERE + the engine; an arch-test pins the set closed (the sibling
//  of the closed `intrinsic.<op>` registry and the closed scalar-leaf set).
// ═══════════════════════════════════════════════════════════════════════════

record  CharRange { lo: Char, hi: Char }        // an inclusive range [lo, hi]
newtype CharClass = List<CharRange, 8>          // a bounded set of ranges

const digit: CharClass = [ CharRange('0', '9') ];
const hex:   CharClass = [ CharRange('0', '9'), CharRange('a', 'f'), CharRange('A', 'F') ];
const alpha: CharClass = [ CharRange('a', 'z'), CharRange('A', 'Z') ];
const alnum: CharClass = [ CharRange('0', '9'), CharRange('a', 'z'), CharRange('A', 'Z') ];
const sign:  CharClass = [ CharRange('+', '+'), CharRange('-', '-') ];
const ws:    CharClass = [ CharRange(' ', ' '), CharRange('\t', '\t') ];

// ═══════════════════════════════════════════════════════════════════════════
//  The closed grammar-form set — every node of a `pattern` is EXACTLY one of these.
//  The Rust engine implements this set and nothing else; a new form is a variant HERE
//  + the engine, pinned closed by an arch-test. NO whole-lexeme alternation, NO
//  recursion, NO unbounded `*` — those are the parser's, one rung up (§1).
//
//  Surface spelling (inside a backtick `pattern`)          → form
//    digit  hex  alpha  alnum  sign  ws                    → Class   (bareword class name)
//    'x'                                                    → Char    (single quoted char)
//    a b                                                    → Seq     (juxtaposition)
//    'N' | 'S'                                              → Alt     (finite, single-char)
//    p{k}   p{k,m}                                          → Repeat  (bounded repetition)
//    p?                                                     → Optional
//    p+                                                     → OneOrMore  (bounded by capture width)
//    <name: p>                                              → Capture (named → caps.name)
//    digit+ sep ','                                         → Sep     (separators, scanned+stripped)
//    <barewordref>                                          → a `const` sub-pattern (composed)
// ═══════════════════════════════════════════════════════════════════════════

data Form {
   Class(CharClass),               // match one char in the class
   Char(Char),                     // match one literal char verbatim
   Seq(List<Form, 16>),            // sequence of sub-forms, in order
   Alt(List<Char, 8>),             // finite single-char alternation: a char in the set
   Repeat(Form, u16, u16),         // p{k,m}: k..=m repetitions (p{k} is k..=k)
   Optional(Form),                 // p?: 0 or 1
   OneOrMore(Form),                // p+: 1..=bound (bound taken from the capture's target width)
   Capture(String, Form),          // <name: p>
   Sep(Form, Char),                // p sep 'c': the run scanned with 'c' separators, which are stripped
}

// ═══════════════════════════════════════════════════════════════════════════
//  CAPTURE TYPING — the rule that gives `caps.<name>` its type so a `from_literal`
//  body type-checks. Each `<name: p>` becomes a field on the synthesized `Captures`
//  record, typed by p's SHAPE. The checker applies this at settle-time; it is a
//  compile-time rule, like `Floor.ck`'s `(float, size) → clif`. The closed table:
//
//    p's shape                              caps.name : type    parsed as
//    ─────────────────────────────────────  ─────────────────   ──────────────────
//    digit{k} / digit+ / digit{k,m} (±sep)  Int                 decimal, seps stripped
//    hex{k} / hex+                          Int                 hexadecimal
//    digit+ '.' digit+   (decimal shape)    Float               f64 parse
//    a single Char / an Alt of chars        Char                the matched char
//    alpha+ / alnum+                        String<N>           the matched substring
//    p?  (Optional)                         Option<T>           None if absent (unwrap with match)
//    a `const` sub-pattern reference        that sub-pattern's inferred type
//
//  Integer captures are `Int` (i64) so the arithmetic bodies self-type cleanly (owner
//  default, 2026-07-11 — flip to `u64` here if unsigned is wanted).
//
//  `from_literal(caps) -> T` — the MEANING (captures → the rep) — is a FOLDABLE-
//  SUBLANGUAGE function declared per type in `Types.ck` (plan_literals §5: capture
//  fields + Prelude arithmetic + const-folding `if`/`match` + the constructor;
//  NO loops, NO I/O, NO allocation), so a CONSTANT literal folds to `iconst`(s) at
//  compile time by the value-type law (plan_values_02 §4a). (`??` removed from the
//  fold sublanguage — owner ruling 2026-07-19: today it would require Rust growth
//  (the lexer glyph table — the novel-glyph lexer is open debt #48), so Option
//  handling is const-folding match; `??` may return only as pure CkLang content —
//  an `Operators.ck` row + a `Prelude` trait impl, zero Rust — once the glyph
//  vocabulary is content-driven.)
// ═══════════════════════════════════════════════════════════════════════════

// ═══════════════════════════════════════════════════════════════════════════
//  Sub-patterns compose as ordinary `const Pattern`s — pure CkLang, referenced by
//  bareword inside a `<name: …>` capture. Their capture type is their shape's type
//  (the table above): `NS`/`EW` → Char, `deg` → Float. Add your own the same way.
// ═══════════════════════════════════════════════════════════════════════════

const NS:  Pattern = `'N' | 'S'`;               // Char
const EW:  Pattern = `'E' | 'W'`;               // Char
const deg: Pattern = `digit+ '.' digit+`;       // Float
