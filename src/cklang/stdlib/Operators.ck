// Authored spec: repo-root Operators.ck. This is the loader-live copy —
// embedded by `ck_parser` via `include_str!` so the parser's default operator
// table has ONE content source (operators B1, owner decision).
//
// ONE deliberate divergence from the authored file: the `&&` / `||` bodies use
// the IMPLEMENTED block `if` (`if a { b } else { false }`) instead of the
// authored `if a then b else false`. The `then`-form is design-only — the v0
// bootstrap parser implements `if Expr Block else Block` (docs/impl/03-parser.md
// §slice-21), not a `then`-ternary. Only the operator HEADER (fixity, glyph,
// precedence) feeds the parse-time table; the body is B2's (resolve/desugar)
// concern, and this form keeps the loader-live copy parse-clean today.
//
// Operators.ck — every operator symbol is DECLARED here: its fixity, precedence,
// the trait it dispatches to, and its body. The compiler holds NO built-in `+`, no
// hidden precedence, no operator table. This file IS the table.
//
// The parser is a generic precedence-climbing engine fed by these declarations
// (plan_operators §5), exactly as the lexer is fed the literal-claim set. Remove a
// declaration and its symbol becomes a lex/parse error — the language declares its
// own syntax. An operator application desugars to its body:
//   a + b  →  trait.add(a, b)  →  the resolved impl Add<A,B,R>  →  Floor::iadd  (Prelude.ck)
// `trait` is the witness parameter named by the `trait:` field; resolution picks
// the unique impl by the operand PAIR `[A, B]` (coherence — exactly one; the result
// `R` is the pair's determined output, plan_coherence §1). Binary-op traits are the
// fully general `Op<A, B, R>` (owner decision, 2026-07-10), so `Time - Time` and
// `i8 + f32` are ordinary rows — the operand type variables are named independently.
// Comparisons (`Ord`/`Equals`) bind `<T>` — HOMOGENEOUS, you do not order/equate
// across types (owner-locked, plan_traits §1a); unary ops bind `<T>`.
//
// NO ASSOCIATIVITY (owner decision, 2026-07-11). An operator declares ONLY its
// precedence — never left/right/none. Chaining two operators at the SAME precedence
// does not parse; the grouping is written with parentheses: `a + b + c` is a parse
// error, `(a + b) + c` is not. Associativity is mathematical reasoning about whether
// `(a·b)·c == a·(b·c)` — it would matter only to a compiler that reassociates for
// memoization, a separate analysis, never a property the SURFACE language spells. Be
// explicit. Precedence still orders DIFFERENT operators (`a + b * c` is `a + (b * c)`
// — `*` binds tighter); only SAME-precedence chains need the parentheses.
//
// THE PRECEDENCE LADDER LIVES HERE (plan_operators §2: "the prelude owns the
// ladder"). Higher binds tighter. C-ordered. Method names match Prelude.ck 1:1.
//
// Target-state: lands in plan.md slice 7 (operators), where the `binop_lower`
// `BinOp`-match arms die and these declarations replace them. Depends on the traits
// (Prelude.ck) and the floor (Floor.ck).

mod Operators

// ═══════════════════════════════════════════════════════════════════════════
//  Prefix unary — precedence 11 (binds tighter than any infix). One operand, so
//  there is nothing to associate: `!!a` is unambiguously `!(!a)`.
// ═══════════════════════════════════════════════════════════════════════════

operator prefix - {
   precedence: 11,
   trait: Neg<T>,
} (a: T) -> T = trait.neg(a)

operator prefix ~ {
   precedence: 11,
   trait: BitNot<T>,
} (a: T) -> T = trait.bnot(a)

operator prefix ! {
   precedence: 11,
   trait: Not<T>,
} (a: T) -> T = trait.not(a)

// ═══════════════════════════════════════════════════════════════════════════
//  Multiplicative — `* / %`, precedence 10.
// ═══════════════════════════════════════════════════════════════════════════

operator infix * {
   precedence: 10,
   trait: Mul<A, B, R>,
} (a: A, b: B) -> R = trait.mul(a, b)

operator infix / {
   precedence: 10,
   trait: Div<A, B, R>,
} (a: A, b: B) -> R = trait.div(a, b)

operator infix % {
   precedence: 10,
   trait: Rem<A, B, R>,
} (a: A, b: B) -> R = trait.rem(a, b)

// ═══════════════════════════════════════════════════════════════════════════
//  Additive — `+ -`, precedence 9. `+` is PURELY NUMERIC — it never means concat
//  (that is `++` below); the two can never be confused.
// ═══════════════════════════════════════════════════════════════════════════

operator infix + {
   precedence: 9,
   trait: Add<A, B, R>,
} (a: A, b: B) -> R = trait.add(a, b)

operator infix - {
   precedence: 9,
   trait: Sub<A, B, R>,
} (a: A, b: B) -> R = trait.sub(a, b)

// ═══════════════════════════════════════════════════════════════════════════
//  Concatenation — `++`, precedence 8. On String AND List (Concat, Prelude). NOT
//  `Add`; NOT `..` (the range/spread sigil). One symbol, one job. The result bound
//  is the sum of the operand bounds — `String<2> ++ String<3> -> String<5>`.
// ═══════════════════════════════════════════════════════════════════════════

operator infix ++ {
   precedence: 8,
   trait: Concat<A, B, R>,
} (a: A, b: B) -> R = trait.concat(a, b)

// ═══════════════════════════════════════════════════════════════════════════
//  Shift — `<< >>`, precedence 7. Bit algebra (plan_values_02 §4c). The value `A`,
//  the count `B`, the result `R`.
// ═══════════════════════════════════════════════════════════════════════════

operator infix << {
   precedence: 7,
   trait: Shl<A, B, R>,
} (a: A, n: B) -> R = trait.shl(a, n)

operator infix >> {
   precedence: 7,
   trait: Shr<A, B, R>,
} (a: A, n: B) -> R = trait.shr(a, n)

// ═══════════════════════════════════════════════════════════════════════════
//  Relational — `< <= > >=`, precedence 6. `a < b < c` does not parse (no
//  associativity — universal); write `(a < b) < c`. The trait is `Ord<T>`
//  (HOMOGENEOUS — you do not order across types).
// ═══════════════════════════════════════════════════════════════════════════

operator infix < {
   precedence: 6,
   trait: Ord<T>,
} (a: T, b: T) -> Bool = trait.lt(a, b)

operator infix <= {
   precedence: 6,
   trait: Ord<T>,
} (a: T, b: T) -> Bool = trait.le(a, b)

operator infix > {
   precedence: 6,
   trait: Ord<T>,
} (a: T, b: T) -> Bool = trait.gt(a, b)

operator infix >= {
   precedence: 6,
   trait: Ord<T>,
} (a: T, b: T) -> Bool = trait.ge(a, b)

// ═══════════════════════════════════════════════════════════════════════════
//  Equality — `== !=`, precedence 5. `a == b == c` does not parse; write
//  `(a == b) == c`. The trait is `Equals`, never `Eq` (plan_traits.md).
// ═══════════════════════════════════════════════════════════════════════════

operator infix == {
   precedence: 5,
   trait: Equals<T>,
} (a: T, b: T) -> Bool = trait.equals(a, b)

operator infix != {
   precedence: 5,
   trait: Equals<T>,
} (a: T, b: T) -> Bool = trait.not_equals(a, b)

// ═══════════════════════════════════════════════════════════════════════════
//  Bitwise — `&` (4), `^` (3), `|` (2). Bit algebra (§4c). `^` is bitwise xor
//  (never pow — pow has no operator symbol, plan_values_02 §4b).
// ═══════════════════════════════════════════════════════════════════════════

operator infix & {
   precedence: 4,
   trait: BitAnd<A, B, R>,
} (a: A, b: B) -> R = trait.band(a, b)

operator infix ^ {
   precedence: 3,
   trait: BitXor<A, B, R>,
} (a: A, b: B) -> R = trait.bxor(a, b)

operator infix | {
   precedence: 2,
   trait: BitOr<A, B, R>,
} (a: A, b: B) -> R = trait.bor(a, b)

// ═══════════════════════════════════════════════════════════════════════════
//  Logical — `&&` (1) and `||` (0). The two loosest slots (C-ordered). No `trait:`
//  witness: the body is an inline `if`, so they short-circuit. `a && b && c` needs
//  parentheses like every other same-precedence chain.
// ═══════════════════════════════════════════════════════════════════════════

operator infix && {
   precedence: 1,
} (a: Bool, b: Bool) -> Bool = if a { b } else { false }

operator infix || {
   precedence: 0,
} (a: Bool, b: Bool) -> Bool = if a { true } else { b }
