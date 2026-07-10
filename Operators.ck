// Operators.ck — every operator symbol is DECLARED here: its fixity, precedence,
// associativity, the trait it dispatches to, and its body. The compiler holds NO
// built-in `+`, no hidden precedence, no operator table. This file IS the table.
//
// The parser is a generic precedence-climbing engine fed by these declarations
// (plan_operators §5), exactly as the lexer is fed the literal-claim set. Remove a
// declaration and its symbol becomes a lex/parse error — the language declares its
// own syntax. An operator application desugars to its body:
//   a + b  →  trait.add(a, b)  →  the resolved impl Add<T>  →  Floor.iadd  (Prelude.ck)
// `trait` is the witness parameter named by the `trait:` field; resolution picks
// the unique `(Trait, T)` impl by operand type (coherence — exactly one).
//
// THE PRECEDENCE LADDER LIVES HERE (plan_operators §2: "the prelude owns the
// ladder"). Higher binds tighter. C-ordered. Method names match Prelude.ck 1:1.
//
// TWO DELIBERATE ABSENCES:
//   • `&&` / `||` are NOT declared. They are control-flow, not trait operators —
//     a trait call evaluates both operands, which would destroy short-circuit. They
//     keep the compiler's `if a then b else false` CFG desugar and are the SOLE
//     allow-listed exception in the parser/lowering arch-tests (plan_operators §4).
//   • `^` (bitwise xor) is NOT declared. The leaf (`Floor.bxor`) and the trait
//     (`BitXor`, Prelude.ck) exist, but no symbol is assigned — plan_values_02 §4b
//     omits xor and reserves `^`. Until an owner decision, xor is reachable only as
//     `BitXor::bxor(a, b)`. The precedence slot (3, between `&` and `|`) is held.
//
// Target-state: lands in plan.md slice 5 (operators), where the `binop_lower`
// `BinOp`-match arms die and these declarations replace them. Depends on the traits
// (Prelude.ck) and the floor (Floor.ck).

mod Operators

// ═══════════════════════════════════════════════════════════════════════════
//  Prefix unary — precedence 11 (binds tighter than any infix). No associativity:
//  a one-sided operator has nothing to associate (writing it is a declaration error).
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
//  Multiplicative — `* / %`, precedence 10, left.
// ═══════════════════════════════════════════════════════════════════════════

operator infix * {
   associativity: left,
   precedence: 10,
   trait: Mul<T>,
} (a: T, b: T) -> T = trait.mul(a, b)

operator infix / {
   associativity: left,
   precedence: 10,
   trait: Div<T>,
} (a: T, b: T) -> T = trait.div(a, b)

operator infix % {
   associativity: left,
   precedence: 10,
   trait: Rem<T>,
} (a: T, b: T) -> T = trait.rem(a, b)

// ═══════════════════════════════════════════════════════════════════════════
//  Additive — `+ -`, precedence 9, left. `+` is PURELY NUMERIC — it never means
//  concat (that is `++` below); the two can never be confused.
// ═══════════════════════════════════════════════════════════════════════════

operator infix + {
   associativity: left,
   precedence: 9,
   trait: Add<T>,
} (a: T, b: T) -> T = trait.add(a, b)

operator infix - {
   associativity: left,
   precedence: 9,
   trait: Sub<T>,
} (a: T, b: T) -> T = trait.sub(a, b)

// ═══════════════════════════════════════════════════════════════════════════
//  Concatenation — `++`, precedence 8, left. On String AND List (Concat, Prelude).
//  NOT `Add`; NOT `..` (the range/spread sigil). One symbol, one job.
// ═══════════════════════════════════════════════════════════════════════════

operator infix ++ {
   associativity: left,
   precedence: 8,
   trait: Concat<T>,
} (a: T, b: T) -> T = trait.concat(a, b)

// ═══════════════════════════════════════════════════════════════════════════
//  Shift — `<< >>`, precedence 7, left. Bit algebra (plan_values_02 §4c).
// ═══════════════════════════════════════════════════════════════════════════

operator infix << {
   associativity: left,
   precedence: 7,
   trait: Shl<T>,
} (a: T, n: T) -> T = trait.shl(a, n)

operator infix >> {
   associativity: left,
   precedence: 7,
   trait: Shr<T>,
} (a: T, n: T) -> T = trait.shr(a, n)

// ═══════════════════════════════════════════════════════════════════════════
//  Relational — `< <= > >=`, precedence 6, NONE. `a < b < c` does not parse;
//  grouping must be forced by parentheses (CkLang no-ambiguity stance, §2).
// ═══════════════════════════════════════════════════════════════════════════

operator infix < {
   associativity: none,
   precedence: 6,
   trait: Ord<T>,
} (a: T, b: T) -> Bool = trait.lt(a, b)

operator infix <= {
   associativity: none,
   precedence: 6,
   trait: Ord<T>,
} (a: T, b: T) -> Bool = trait.le(a, b)

operator infix > {
   associativity: none,
   precedence: 6,
   trait: Ord<T>,
} (a: T, b: T) -> Bool = trait.gt(a, b)

operator infix >= {
   associativity: none,
   precedence: 6,
   trait: Ord<T>,
} (a: T, b: T) -> Bool = trait.ge(a, b)

// ═══════════════════════════════════════════════════════════════════════════
//  Equality — `== !=`, precedence 5, NONE. `a == b == c` does not parse (§2).
//  The trait is `Equals`, never `Eq` (plan_traits.md).
// ═══════════════════════════════════════════════════════════════════════════

operator infix == {
   associativity: none,
   precedence: 5,
   trait: Equals<T>,
} (a: T, b: T) -> Bool = trait.equals(a, b)

operator infix != {
   associativity: none,
   precedence: 5,
   trait: Equals<T>,
} (a: T, b: T) -> Bool = trait.not_equals(a, b)

// ═══════════════════════════════════════════════════════════════════════════
//  Bitwise — `&` (4) and `|` (2), left. `^` (xor) holds precedence slot 3 but is
//  UNDECLARED pending its symbol (see header). Bit algebra (§4c).
// ═══════════════════════════════════════════════════════════════════════════

operator infix & {
   associativity: left,
   precedence: 4,
   trait: BitAnd<T>,
} (a: T, b: T) -> T = trait.band(a, b)

operator infix | {
   associativity: left,
   precedence: 2,
   trait: BitOr<T>,
} (a: T, b: T) -> T = trait.bor(a, b)
