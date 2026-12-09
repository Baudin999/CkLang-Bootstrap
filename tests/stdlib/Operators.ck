// Operators.ck — every operator symbol is DECLARED here: its fixity, precedence,
// the trait it dispatches to, and its body. The compiler holds NO built-in `+`, no
// hidden precedence, no operator table. This file IS the table.
//
// The parser is a generic precedence-climbing engine fed by these declarations,
// exactly as the lexer is fed the literal-claim set. Remove a declaration and
// its symbol becomes a lex/parse error — the language declares its own syntax.
// An operator application desugars to its body:
//   a + b  →  trait.add(a, b)  →  the resolved impl Add<A,B,R>  →  Floor::iadd  (Prelude.ck)
// `trait` is the witness parameter named by the `trait:` field; resolution picks
// the unique impl by the operand PAIR `[A, B]` (coherence — exactly one; the result
// `R` is the pair's determined output). Binary-op traits are the fully general
// `Op<A, B, R>` (owner decision, 2026-07-10), so `Time - Time` and `i8 + i64`
// are ordinary rows — the operand type variables are named independently.
// Comparisons (`Ord`/`Equals`) bind `<T>` — HOMOGENEOUS, you do not order/equate
// across types (owner-locked); unary ops bind `<T>`.
//
// CHAINS GROUP LEFT TO RIGHT (owner decision, 2026-12-08, which overturns the 2026-07-11 "no associativity"). An
// operator declares ONLY its precedence — never left/right/none. Precedence orders DIFFERENT operators first
// (`a + b * c` is `a + (b * c)`); a chain of ONE precedence then groups left to right, as written: `a - b + c` is
// `(a - b) + c`, `a ++ b ++ c` is `(a ++ b) ++ c`, `a && b && c` is `(a && b) && c`. That is the language's one rule,
// not a property of an operator, and the compiler never regroups a chain because an operator looks associative: for
// bounded integers `(a + b) + c` can overflow where `a + (b + c)` does not, so the proofs see the grouping written.
// The one exception is an operator whose result is no operand of its own kind, a comparison: `a < b < c` and
// `a == b == c` are refused, write `a < b && b < c`. Sizes read this table, so `n + 2 - 2` groups the same way.
//
// THE PRECEDENCE LADDER LIVES HERE. Higher binds tighter. C-ordered. Method
// names match Prelude.ck 1:1.
//
// Depends on the traits (Prelude.ck) and the floor (Floor.ckh).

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
//  Multiplicative — `* / rem`, precedence 10. `%` is no operator: a glyph is an operator or a marker, never both.
// ═══════════════════════════════════════════════════════════════════════════

operator infix * {
   precedence: 10,
   trait: Mul<A, B, R>,
} (a: A, b: B) -> R = trait.mul(a, b)

operator infix / {
   precedence: 10,
   trait: Div<A, B, R>,
} (a: A, b: B) -> R = trait.div(a, b)

operator infix rem {
   precedence: 10,
   trait: Rem<A, B, R>,
} (a: A, b: B) -> R = trait.remainder(a, b)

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
//  Shift — `<< >>`, precedence 7. The value `A`,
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
//  Relational — `< <= > >=`, precedence 6. `a < b < c` is refused (a
//  comparison yields Bool from two `T`, so it does not chain); write `a < b && b < c`. The trait is `Ord<T>`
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
//  Equality — `== !=`, precedence 5. `a == b == c` is refused like a
//  relational chain; write `a == b && b == c`. The trait is `Equals`, never `Eq`.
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
//  Bitwise — `&` (4), `^` (3), `|` (2). `^` is bitwise xor
//  (never pow — pow has no operator symbol).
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
//  witness: the body is an inline `if`, so they short-circuit. `a && b && c` is
//  `(a && b) && c`, like every other same-precedence chain.
// ═══════════════════════════════════════════════════════════════════════════

operator infix && {
   precedence: 1,
} (a: Bool, b: Bool) -> Bool = if a { b } else { false }

operator infix || {
   precedence: 0,
} (a: Bool, b: Bool) -> Bool = if a { true } else { b }
