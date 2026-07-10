// Prelude.ck — the operator-trait tier: every operator is a trait method, and
// every Primitive impl is written out, ONE PER CONCRETE TYPE, calling exactly one
// Floor leaf.
//
// There is no generic `impl Add<T: Integer>`, no macro, no compiler arm. The impl
// a program selects — by operand type, coherence guarantees exactly one — is the
// impl that names the leaf. `Add<i32>` and `Add<u32>` both call `Floor.iadd` (add
// is sign-blind), but `Div<i32>` calls `Floor.sdiv` and `Div<u32>` calls
// `Floor.udiv`: the signedness SPLIT is which impl was written, never a tag the
// compiler reads. "The impl picks, the compiler emits."
//
// This is the destination the `binop_lower` arms lower onto (plan_operators §3):
//   a + b  →  Add::add(a, b)  →  the selected impl  →  Floor.iadd  →  intrinsic.iadd
// The compiler invents no method and adds no leaf. Bodies bottom out in Floor.ck;
// NOTHING here is `= intrinsic` — only Floor.ck may name a machine op.
//
// Manifest and repetitive ON PURPOSE (owner decision, 2026-07-10): fully spelled
// out beats clever. The repetition is the point — every path is visible.
//
// Target-state: the traits land in plan.md slice 4 (traits); the operator symbols
// that reach these methods land in slice 5 (operators). `Concat` / `Pow` /
// `Convert` / `Show` are DECLARED here; their CkLang impls need the String/List
// value type and land with plan_values_02 Steps 5–6 — noted below, not faked.

mod Prelude

// ═══════════════════════════════════════════════════════════════════════════
//  Arithmetic — Add / Sub / Mul share the sign-blind integer leaf
// ═══════════════════════════════════════════════════════════════════════════

trait Add<T> {
   fn add(a: T, b: T) -> T
}

impl Add<i8>  { fn add(a: i8,  b: i8)  -> i8  = Floor.iadd(a, b) }
impl Add<i16> { fn add(a: i16, b: i16) -> i16 = Floor.iadd(a, b) }
impl Add<i32> { fn add(a: i32, b: i32) -> i32 = Floor.iadd(a, b) }
impl Add<i64> { fn add(a: i64, b: i64) -> i64 = Floor.iadd(a, b) }
impl Add<u8>  { fn add(a: u8,  b: u8)  -> u8  = Floor.iadd(a, b) }
impl Add<u16> { fn add(a: u16, b: u16) -> u16 = Floor.iadd(a, b) }
impl Add<u32> { fn add(a: u32, b: u32) -> u32 = Floor.iadd(a, b) }
impl Add<u64> { fn add(a: u64, b: u64) -> u64 = Floor.iadd(a, b) }
impl Add<f32> { fn add(a: f32, b: f32) -> f32 = Floor.fadd(a, b) }
impl Add<f64> { fn add(a: f64, b: f64) -> f64 = Floor.fadd(a, b) }

trait Sub<T> {
   fn sub(a: T, b: T) -> T
}

impl Sub<i8>  { fn sub(a: i8,  b: i8)  -> i8  = Floor.isub(a, b) }
impl Sub<i16> { fn sub(a: i16, b: i16) -> i16 = Floor.isub(a, b) }
impl Sub<i32> { fn sub(a: i32, b: i32) -> i32 = Floor.isub(a, b) }
impl Sub<i64> { fn sub(a: i64, b: i64) -> i64 = Floor.isub(a, b) }
impl Sub<u8>  { fn sub(a: u8,  b: u8)  -> u8  = Floor.isub(a, b) }
impl Sub<u16> { fn sub(a: u16, b: u16) -> u16 = Floor.isub(a, b) }
impl Sub<u32> { fn sub(a: u32, b: u32) -> u32 = Floor.isub(a, b) }
impl Sub<u64> { fn sub(a: u64, b: u64) -> u64 = Floor.isub(a, b) }
impl Sub<f32> { fn sub(a: f32, b: f32) -> f32 = Floor.fsub(a, b) }
impl Sub<f64> { fn sub(a: f64, b: f64) -> f64 = Floor.fsub(a, b) }

trait Mul<T> {
   fn mul(a: T, b: T) -> T
}

impl Mul<i8>  { fn mul(a: i8,  b: i8)  -> i8  = Floor.imul(a, b) }
impl Mul<i16> { fn mul(a: i16, b: i16) -> i16 = Floor.imul(a, b) }
impl Mul<i32> { fn mul(a: i32, b: i32) -> i32 = Floor.imul(a, b) }
impl Mul<i64> { fn mul(a: i64, b: i64) -> i64 = Floor.imul(a, b) }
impl Mul<u8>  { fn mul(a: u8,  b: u8)  -> u8  = Floor.imul(a, b) }
impl Mul<u16> { fn mul(a: u16, b: u16) -> u16 = Floor.imul(a, b) }
impl Mul<u32> { fn mul(a: u32, b: u32) -> u32 = Floor.imul(a, b) }
impl Mul<u64> { fn mul(a: u64, b: u64) -> u64 = Floor.imul(a, b) }
impl Mul<f32> { fn mul(a: f32, b: f32) -> f32 = Floor.fmul(a, b) }
impl Mul<f64> { fn mul(a: f64, b: f64) -> f64 = Floor.fmul(a, b) }

// ═══════════════════════════════════════════════════════════════════════════
//  Divide & remainder — HERE the type picks a different leaf (signed vs unsigned)
// ═══════════════════════════════════════════════════════════════════════════

trait Div<T> {
   fn div(a: T, b: T) -> T
}

impl Div<i8>  { fn div(a: i8,  b: i8)  -> i8  = Floor.sdiv(a, b) }   // signed → sdiv
impl Div<i16> { fn div(a: i16, b: i16) -> i16 = Floor.sdiv(a, b) }
impl Div<i32> { fn div(a: i32, b: i32) -> i32 = Floor.sdiv(a, b) }
impl Div<i64> { fn div(a: i64, b: i64) -> i64 = Floor.sdiv(a, b) }
impl Div<u8>  { fn div(a: u8,  b: u8)  -> u8  = Floor.udiv(a, b) }   // unsigned → udiv
impl Div<u16> { fn div(a: u16, b: u16) -> u16 = Floor.udiv(a, b) }
impl Div<u32> { fn div(a: u32, b: u32) -> u32 = Floor.udiv(a, b) }
impl Div<u64> { fn div(a: u64, b: u64) -> u64 = Floor.udiv(a, b) }
impl Div<f32> { fn div(a: f32, b: f32) -> f32 = Floor.fdiv(a, b) }   // float → fdiv
impl Div<f64> { fn div(a: f64, b: f64) -> f64 = Floor.fdiv(a, b) }

// `%` is integer-only — there is no float remainder leaf (plan_values_02 §4b).
trait Rem<T> {
   fn rem(a: T, b: T) -> T
}

impl Rem<i8>  { fn rem(a: i8,  b: i8)  -> i8  = Floor.srem(a, b) }   // signed → srem
impl Rem<i16> { fn rem(a: i16, b: i16) -> i16 = Floor.srem(a, b) }
impl Rem<i32> { fn rem(a: i32, b: i32) -> i32 = Floor.srem(a, b) }
impl Rem<i64> { fn rem(a: i64, b: i64) -> i64 = Floor.srem(a, b) }
impl Rem<u8>  { fn rem(a: u8,  b: u8)  -> u8  = Floor.urem(a, b) }   // unsigned → urem
impl Rem<u16> { fn rem(a: u16, b: u16) -> u16 = Floor.urem(a, b) }
impl Rem<u32> { fn rem(a: u32, b: u32) -> u32 = Floor.urem(a, b) }
impl Rem<u64> { fn rem(a: u64, b: u64) -> u64 = Floor.urem(a, b) }

// ═══════════════════════════════════════════════════════════════════════════
//  Unary negate — `-a`. Integer `ineg` is sign-blind (unsigned wraps, two's
//  complement — total, no guard, plan_values_02 §1.5); floats use `fneg`.
// ═══════════════════════════════════════════════════════════════════════════

trait Neg<T> {
   fn neg(a: T) -> T
}

impl Neg<i8>  { fn neg(a: i8)  -> i8  = Floor.ineg(a) }
impl Neg<i16> { fn neg(a: i16) -> i16 = Floor.ineg(a) }
impl Neg<i32> { fn neg(a: i32) -> i32 = Floor.ineg(a) }
impl Neg<i64> { fn neg(a: i64) -> i64 = Floor.ineg(a) }
impl Neg<u8>  { fn neg(a: u8)  -> u8  = Floor.ineg(a) }
impl Neg<u16> { fn neg(a: u16) -> u16 = Floor.ineg(a) }
impl Neg<u32> { fn neg(a: u32) -> u32 = Floor.ineg(a) }
impl Neg<u64> { fn neg(a: u64) -> u64 = Floor.ineg(a) }
impl Neg<f32> { fn neg(a: f32) -> f32 = Floor.fneg(a) }
impl Neg<f64> { fn neg(a: f64) -> f64 = Floor.fneg(a) }

// ═══════════════════════════════════════════════════════════════════════════
//  Equality — `==` / `!=`. eq/ne are sign-blind (`ieq`/`ine`); every int-repr
//  type (incl. Char, Bool, bit) uses them; floats use `feq`/`fne`.
// ═══════════════════════════════════════════════════════════════════════════

trait Equals<T> {
   fn equals(a: T, b: T)     -> Bool
   fn not_equals(a: T, b: T) -> Bool
}

impl Equals<i8>   { fn equals(a: i8,   b: i8)   -> Bool = Floor.ieq(a, b)   fn not_equals(a: i8,   b: i8)   -> Bool = Floor.ine(a, b) }
impl Equals<i16>  { fn equals(a: i16,  b: i16)  -> Bool = Floor.ieq(a, b)   fn not_equals(a: i16,  b: i16)  -> Bool = Floor.ine(a, b) }
impl Equals<i32>  { fn equals(a: i32,  b: i32)  -> Bool = Floor.ieq(a, b)   fn not_equals(a: i32,  b: i32)  -> Bool = Floor.ine(a, b) }
impl Equals<i64>  { fn equals(a: i64,  b: i64)  -> Bool = Floor.ieq(a, b)   fn not_equals(a: i64,  b: i64)  -> Bool = Floor.ine(a, b) }
impl Equals<u8>   { fn equals(a: u8,   b: u8)   -> Bool = Floor.ieq(a, b)   fn not_equals(a: u8,   b: u8)   -> Bool = Floor.ine(a, b) }
impl Equals<u16>  { fn equals(a: u16,  b: u16)  -> Bool = Floor.ieq(a, b)   fn not_equals(a: u16,  b: u16)  -> Bool = Floor.ine(a, b) }
impl Equals<u32>  { fn equals(a: u32,  b: u32)  -> Bool = Floor.ieq(a, b)   fn not_equals(a: u32,  b: u32)  -> Bool = Floor.ine(a, b) }
impl Equals<u64>  { fn equals(a: u64,  b: u64)  -> Bool = Floor.ieq(a, b)   fn not_equals(a: u64,  b: u64)  -> Bool = Floor.ine(a, b) }
impl Equals<Char> { fn equals(a: Char, b: Char) -> Bool = Floor.ieq(a, b)   fn not_equals(a: Char, b: Char) -> Bool = Floor.ine(a, b) }
impl Equals<Bool> { fn equals(a: Bool, b: Bool) -> Bool = Floor.ieq(a, b)   fn not_equals(a: Bool, b: Bool) -> Bool = Floor.ine(a, b) }
impl Equals<bit>  { fn equals(a: bit,  b: bit)  -> Bool = Floor.ieq(a, b)   fn not_equals(a: bit,  b: bit)  -> Bool = Floor.ine(a, b) }
impl Equals<f32>  { fn equals(a: f32,  b: f32)  -> Bool = Floor.feq(a, b)   fn not_equals(a: f32,  b: f32)  -> Bool = Floor.fne(a, b) }
impl Equals<f64>  { fn equals(a: f64,  b: f64)  -> Bool = Floor.feq(a, b)   fn not_equals(a: f64,  b: f64)  -> Bool = Floor.fne(a, b) }

// ═══════════════════════════════════════════════════════════════════════════
//  Ordering — `<` `<=` `>` `>=`. THE signedness split: signed → s-leaves,
//  unsigned → u-leaves, float → f-leaves. Char orders by codepoint (unsigned).
// ═══════════════════════════════════════════════════════════════════════════

trait Ord<T> {
   fn lt(a: T, b: T) -> Bool
   fn le(a: T, b: T) -> Bool
   fn gt(a: T, b: T) -> Bool
   fn ge(a: T, b: T) -> Bool
}

impl Ord<i8> {
   fn lt(a: i8, b: i8) -> Bool = Floor.slt(a, b)
   fn le(a: i8, b: i8) -> Bool = Floor.sle(a, b)
   fn gt(a: i8, b: i8) -> Bool = Floor.sgt(a, b)
   fn ge(a: i8, b: i8) -> Bool = Floor.sge(a, b)
}
impl Ord<i16> {
   fn lt(a: i16, b: i16) -> Bool = Floor.slt(a, b)
   fn le(a: i16, b: i16) -> Bool = Floor.sle(a, b)
   fn gt(a: i16, b: i16) -> Bool = Floor.sgt(a, b)
   fn ge(a: i16, b: i16) -> Bool = Floor.sge(a, b)
}
impl Ord<i32> {
   fn lt(a: i32, b: i32) -> Bool = Floor.slt(a, b)
   fn le(a: i32, b: i32) -> Bool = Floor.sle(a, b)
   fn gt(a: i32, b: i32) -> Bool = Floor.sgt(a, b)
   fn ge(a: i32, b: i32) -> Bool = Floor.sge(a, b)
}
impl Ord<i64> {
   fn lt(a: i64, b: i64) -> Bool = Floor.slt(a, b)
   fn le(a: i64, b: i64) -> Bool = Floor.sle(a, b)
   fn gt(a: i64, b: i64) -> Bool = Floor.sgt(a, b)
   fn ge(a: i64, b: i64) -> Bool = Floor.sge(a, b)
}
impl Ord<u8> {
   fn lt(a: u8, b: u8) -> Bool = Floor.ult(a, b)
   fn le(a: u8, b: u8) -> Bool = Floor.ule(a, b)
   fn gt(a: u8, b: u8) -> Bool = Floor.ugt(a, b)
   fn ge(a: u8, b: u8) -> Bool = Floor.uge(a, b)
}
impl Ord<u16> {
   fn lt(a: u16, b: u16) -> Bool = Floor.ult(a, b)
   fn le(a: u16, b: u16) -> Bool = Floor.ule(a, b)
   fn gt(a: u16, b: u16) -> Bool = Floor.ugt(a, b)
   fn ge(a: u16, b: u16) -> Bool = Floor.uge(a, b)
}
impl Ord<u32> {
   fn lt(a: u32, b: u32) -> Bool = Floor.ult(a, b)
   fn le(a: u32, b: u32) -> Bool = Floor.ule(a, b)
   fn gt(a: u32, b: u32) -> Bool = Floor.ugt(a, b)
   fn ge(a: u32, b: u32) -> Bool = Floor.uge(a, b)
}
impl Ord<u64> {
   fn lt(a: u64, b: u64) -> Bool = Floor.ult(a, b)
   fn le(a: u64, b: u64) -> Bool = Floor.ule(a, b)
   fn gt(a: u64, b: u64) -> Bool = Floor.ugt(a, b)
   fn ge(a: u64, b: u64) -> Bool = Floor.uge(a, b)
}
impl Ord<Char> {                                    // codepoints are non-negative → unsigned
   fn lt(a: Char, b: Char) -> Bool = Floor.ult(a, b)
   fn le(a: Char, b: Char) -> Bool = Floor.ule(a, b)
   fn gt(a: Char, b: Char) -> Bool = Floor.ugt(a, b)
   fn ge(a: Char, b: Char) -> Bool = Floor.uge(a, b)
}
impl Ord<f32> {
   fn lt(a: f32, b: f32) -> Bool = Floor.flt(a, b)
   fn le(a: f32, b: f32) -> Bool = Floor.fle(a, b)
   fn gt(a: f32, b: f32) -> Bool = Floor.fgt(a, b)
   fn ge(a: f32, b: f32) -> Bool = Floor.fge(a, b)
}
impl Ord<f64> {
   fn lt(a: f64, b: f64) -> Bool = Floor.flt(a, b)
   fn le(a: f64, b: f64) -> Bool = Floor.fle(a, b)
   fn gt(a: f64, b: f64) -> Bool = Floor.fgt(a, b)
   fn ge(a: f64, b: f64) -> Bool = Floor.fge(a, b)
}

// ═══════════════════════════════════════════════════════════════════════════
//  Bitwise — `&` `|` `^` `~`. Sign-blind over the integer / bit families.
//  (Operator SYMBOL for `bxor` is not yet assigned — plan_values_02 §4b lists
//  `& | ~ << >>` but not xor, and reserves `^`; until an `operator` decl binds
//  it, `BitXor` is reachable only as `BitXor::bxor(a, b)`. Owner decision pending.)
// ═══════════════════════════════════════════════════════════════════════════

trait BitAnd<T> {
   fn band(a: T, b: T) -> T
}

impl BitAnd<i8>  { fn band(a: i8,  b: i8)  -> i8  = Floor.band(a, b) }
impl BitAnd<i16> { fn band(a: i16, b: i16) -> i16 = Floor.band(a, b) }
impl BitAnd<i32> { fn band(a: i32, b: i32) -> i32 = Floor.band(a, b) }
impl BitAnd<i64> { fn band(a: i64, b: i64) -> i64 = Floor.band(a, b) }
impl BitAnd<u8>  { fn band(a: u8,  b: u8)  -> u8  = Floor.band(a, b) }
impl BitAnd<u16> { fn band(a: u16, b: u16) -> u16 = Floor.band(a, b) }
impl BitAnd<u32> { fn band(a: u32, b: u32) -> u32 = Floor.band(a, b) }
impl BitAnd<u64> { fn band(a: u64, b: u64) -> u64 = Floor.band(a, b) }
impl BitAnd<bit> { fn band(a: bit, b: bit) -> bit = Floor.band(a, b) }

trait BitOr<T> {
   fn bor(a: T, b: T) -> T
}

impl BitOr<i8>  { fn bor(a: i8,  b: i8)  -> i8  = Floor.bor(a, b) }
impl BitOr<i16> { fn bor(a: i16, b: i16) -> i16 = Floor.bor(a, b) }
impl BitOr<i32> { fn bor(a: i32, b: i32) -> i32 = Floor.bor(a, b) }
impl BitOr<i64> { fn bor(a: i64, b: i64) -> i64 = Floor.bor(a, b) }
impl BitOr<u8>  { fn bor(a: u8,  b: u8)  -> u8  = Floor.bor(a, b) }
impl BitOr<u16> { fn bor(a: u16, b: u16) -> u16 = Floor.bor(a, b) }
impl BitOr<u32> { fn bor(a: u32, b: u32) -> u32 = Floor.bor(a, b) }
impl BitOr<u64> { fn bor(a: u64, b: u64) -> u64 = Floor.bor(a, b) }
impl BitOr<bit> { fn bor(a: bit, b: bit) -> bit = Floor.bor(a, b) }

trait BitXor<T> {
   fn bxor(a: T, b: T) -> T
}

impl BitXor<i8>  { fn bxor(a: i8,  b: i8)  -> i8  = Floor.bxor(a, b) }
impl BitXor<i16> { fn bxor(a: i16, b: i16) -> i16 = Floor.bxor(a, b) }
impl BitXor<i32> { fn bxor(a: i32, b: i32) -> i32 = Floor.bxor(a, b) }
impl BitXor<i64> { fn bxor(a: i64, b: i64) -> i64 = Floor.bxor(a, b) }
impl BitXor<u8>  { fn bxor(a: u8,  b: u8)  -> u8  = Floor.bxor(a, b) }
impl BitXor<u16> { fn bxor(a: u16, b: u16) -> u16 = Floor.bxor(a, b) }
impl BitXor<u32> { fn bxor(a: u32, b: u32) -> u32 = Floor.bxor(a, b) }
impl BitXor<u64> { fn bxor(a: u64, b: u64) -> u64 = Floor.bxor(a, b) }
impl BitXor<bit> { fn bxor(a: bit, b: bit) -> bit = Floor.bxor(a, b) }

trait BitNot<T> {
   fn bnot(a: T) -> T
}

impl BitNot<i8>  { fn bnot(a: i8)  -> i8  = Floor.bnot(a) }
impl BitNot<i16> { fn bnot(a: i16) -> i16 = Floor.bnot(a) }
impl BitNot<i32> { fn bnot(a: i32) -> i32 = Floor.bnot(a) }
impl BitNot<i64> { fn bnot(a: i64) -> i64 = Floor.bnot(a) }
impl BitNot<u8>  { fn bnot(a: u8)  -> u8  = Floor.bnot(a) }
impl BitNot<u16> { fn bnot(a: u16) -> u16 = Floor.bnot(a) }
impl BitNot<u32> { fn bnot(a: u32) -> u32 = Floor.bnot(a) }
impl BitNot<u64> { fn bnot(a: u64) -> u64 = Floor.bnot(a) }
impl BitNot<bit> { fn bnot(a: bit) -> bit = Floor.bnot(a) }

// ═══════════════════════════════════════════════════════════════════════════
//  Shifts — `<<` `>>`. Left shift is sign-blind (`ishl`); RIGHT shift is the
//  signedness split (arithmetic `sshr` vs logical `ushr`). The count is the same
//  type as the value (Floor.ishl<T>(a: T, n: T)); a program coerces a wider count.
// ═══════════════════════════════════════════════════════════════════════════

trait Shl<T> {
   fn shl(a: T, n: T) -> T
}

impl Shl<i8>  { fn shl(a: i8,  n: i8)  -> i8  = Floor.ishl(a, n) }
impl Shl<i16> { fn shl(a: i16, n: i16) -> i16 = Floor.ishl(a, n) }
impl Shl<i32> { fn shl(a: i32, n: i32) -> i32 = Floor.ishl(a, n) }
impl Shl<i64> { fn shl(a: i64, n: i64) -> i64 = Floor.ishl(a, n) }
impl Shl<u8>  { fn shl(a: u8,  n: u8)  -> u8  = Floor.ishl(a, n) }
impl Shl<u16> { fn shl(a: u16, n: u16) -> u16 = Floor.ishl(a, n) }
impl Shl<u32> { fn shl(a: u32, n: u32) -> u32 = Floor.ishl(a, n) }
impl Shl<u64> { fn shl(a: u64, n: u64) -> u64 = Floor.ishl(a, n) }
impl Shl<bit> { fn shl(a: bit, n: bit) -> bit = Floor.ishl(a, n) }

trait Shr<T> {
   fn shr(a: T, n: T) -> T
}

impl Shr<i8>  { fn shr(a: i8,  n: i8)  -> i8  = Floor.sshr(a, n) }   // signed → arithmetic
impl Shr<i16> { fn shr(a: i16, n: i16) -> i16 = Floor.sshr(a, n) }
impl Shr<i32> { fn shr(a: i32, n: i32) -> i32 = Floor.sshr(a, n) }
impl Shr<i64> { fn shr(a: i64, n: i64) -> i64 = Floor.sshr(a, n) }
impl Shr<u8>  { fn shr(a: u8,  n: u8)  -> u8  = Floor.ushr(a, n) }   // unsigned → logical
impl Shr<u16> { fn shr(a: u16, n: u16) -> u16 = Floor.ushr(a, n) }
impl Shr<u32> { fn shr(a: u32, n: u32) -> u32 = Floor.ushr(a, n) }
impl Shr<u64> { fn shr(a: u64, n: u64) -> u64 = Floor.ushr(a, n) }
impl Shr<bit> { fn shr(a: bit, n: bit) -> bit = Floor.ushr(a, n) }

// ═══════════════════════════════════════════════════════════════════════════
//  Logical NOT — `!` over Bool. Total and eager (one instruction), so it is an
//  ordinary trait, not the branch-tier carve-out `&&`/`||` are. `!a` is `a == false`.
// ═══════════════════════════════════════════════════════════════════════════

trait Not<T> {
   fn not(a: T) -> T
}

impl Not<Bool> { fn not(a: Bool) -> Bool = Floor.ieq(a, false) }

// ═══════════════════════════════════════════════════════════════════════════
//  Declared, impls PENDING the String/List value type (plan_values_02 Steps 5–6).
//  These bottom out in CkLang over Memory.* / itoa-dtoa, not in a Floor leaf, and
//  need `String<N>` as a first-class value before a body can be written. Declared
//  here so the roster is complete; impls land with the prelude/value slice.
// ═══════════════════════════════════════════════════════════════════════════

// `++` — concatenation, on String AND List (same method, two impls). NOT `Add`;
// `+` is purely numeric. Body: copy into a freshly-bounded region over Memory.*.
trait Concat<T> {
   fn concat(a: T, b: T) -> T
}

// `pow(base, exp)` — compile-time-constant exponent, unrolled to straight-line
// multiplication (no `iexp`/`fexp` leaf exists). `^` is reserved/unused, never pow.
trait Pow<T> {
   fn pow(base: T, exp: T) -> T
}

// Explicit unit/currency conversion — `Money<USD>` → `Money<EUR>`, `Length<Mm>` →
// `Length<Inch>`. NOT a coercion (no machine op; it is arithmetic on a rate). Never
// implicit — the explicitness is the safety (plan_values_02 §4d).
trait Convert<T, U> {
   fn into(x: T) -> U
}

// `Show::show(x) -> String` — values → strings, per-type CkLang impl, never a
// compiler formatter and never auto-derived. Numeric show is CkLang itoa/dtoa over
// the arena (plan_traits.md, absorbing the retired plan_show.md ladder).
trait Show<T> {
   fn show(x: T) -> String
}
