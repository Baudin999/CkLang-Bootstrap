// Prelude.ck — the operator-trait tier's live base (grows toward the root
// `Prelude.ck` spec at the repo root — the authored source of truth).
//
// Every operator is a trait method; every Primitive impl is written out ONE PER
// CONCRETE TYPE, calling exactly one `Floor.*` leaf. Binary-op traits are
// `Op<A, B, R>` (owner, 2026-07-10): the two operands and the result each carry
// their own type. Coherence keys on the INPUT pair `[A, B]` (plan_coherence §1);
// `R` is the output that pair DETERMINES. Homogeneous ops are the diagonal
// (`Add<i8, i8, i8>`); comparisons are `<A, B> -> Bool`; unary ops are `<T>`.
//
// The impl a program selects — by operand pair, coherence guarantees exactly one —
// is the impl that names the leaf. `Add<i32,i32,i32>` and `Add<u32,u32,u32>` both
// call `Floor::iadd` (add is sign-blind); `Div<i32,…>` calls `Floor::sdiv` while
// `Div<u32,…>` calls `Floor::udiv` — the signedness SPLIT is which impl was
// written, never a tag the compiler reads. Bodies bottom out in Floor.ck; NOTHING
// here is `= intrinsic` — only Floor.ck may name a machine op.
//
// OWNED DIVERGENCE from the root spec (traits T-2), each owner-gated, never faked:
//   • The heterogeneous delegating impls (`Add<i8, f32, f32>` + mirror) NOW land
//     (the ruled int→float law, debt #33): the narrow operand reshapes through an
//     EXPLICIT `Convert<i8, f32>` trait call — cross-class `::T` coercion is
//     refused (values_02 §3) — bottoming out in the `Floor::fcvt_from_sint` leaf.
//   • `Concat<String, String, String>` and `Equals<String>` now LAND with real
//     pure-CkLang bodies (operators B2): the `Bytes` ABI-word leaves (`of_str` /
//     `str_len` / `as_str`) + the floor `copy` / `byte_eq` loops make String
//     construction and value-equality expressible without a Rust concat/eq arm.
//   • `Show` now LANDS its integer/Bool/Char/String impls over the live CkLang
//     itoa engines below (2026-07-23); float `Show` stays LAW-deferred on dtoa.
//   • `Concat<List<Int, sa>, List<Int, sb>, List<Int, sa + sb>>` NOW lands too
//     (2026-08-12), the same shape as the String impl with an element stride in
//     place of a byte stride. It became writable when L0 gave a list value its
//     `len` word: a copy needs a count, and the count now exists.
//   • `Pow` (and `Convert` beyond the one `i8→f32` impl) land as DECLARATIONS
//     only — their bodies still need their forks. Never invent a body.
// The primitive operator impls DO land with their real one-line Floor bodies: the
// floor is live and (traits T-1b) these bodies now genuinely typecheck and lower.

mod Prelude

// ═══════════════════════════════════════════════════════════════════════════
//  Arithmetic — Add / Sub / Mul share the sign-blind integer leaf
// ═══════════════════════════════════════════════════════════════════════════

trait Add<A, B, R> {
   fn add(a: A, b: B) -> R
}

impl Add<i8,  i8,  i8>  { fn add(a: i8,  b: i8)  -> i8  = Floor::iadd::<i8>(a, b) }
impl Add<i16, i16, i16> { fn add(a: i16, b: i16) -> i16 = Floor::iadd::<i16>(a, b) }
impl Add<i32, i32, i32> { fn add(a: i32, b: i32) -> i32 = Floor::iadd::<i32>(a, b) }
impl Add<i64, i64, i64> { fn add(a: i64, b: i64) -> i64 = Floor::iadd::<i64>(a, b) }
impl Add<u8,  u8,  u8>  { fn add(a: u8,  b: u8)  -> u8  = Floor::iadd::<u8>(a, b) }
impl Add<byte, byte, byte> { fn add(a: byte, b: byte) -> byte = Floor::iadd::<byte>(a, b) }
impl Add<u16, u16, u16> { fn add(a: u16, b: u16) -> u16 = Floor::iadd::<u16>(a, b) }
impl Add<u32, u32, u32> { fn add(a: u32, b: u32) -> u32 = Floor::iadd::<u32>(a, b) }
impl Add<u64, u64, u64> { fn add(a: u64, b: u64) -> u64 = Floor::iadd::<u64>(a, b) }
impl Add<f8,  f8,  f8>  { fn add(a: f8,  b: f8)  -> f8  = Floor::fadd::<f8>(a, b) }
impl Add<f16, f16, f16> { fn add(a: f16, b: f16) -> f16 = Floor::fadd::<f16>(a, b) }
impl Add<f32, f32, f32> { fn add(a: f32, b: f32) -> f32 = Floor::fadd::<f32>(a, b) }
impl Add<f64, f64, f64> { fn add(a: f64, b: f64) -> f64 = Floor::fadd::<f64>(a, b) }

// ─── The heterogeneous numeric tower — the ONE demonstrated widening pattern ───
// A cross-CLASS op (int + float) reshapes the narrow operand with an EXPLICIT
// `Convert` trait call (int→float has no coercion — cross-class `::T` is refused,
// values_02 §3) and delegates to the homogeneous f32 diagonal above. The widening
// is written, never implicit. `Convert<i8, f32>::into` bottoms out in the ruled
// `Floor::fcvt_from_sint` leaf (target `To` first). These two are the exemplar
// (`i8 + f32`, both orders); the full lattice is authored per-pair the SAME way.
impl Convert<i8, f32> { fn into(x: i8) -> f32 = Floor::fcvt_from_sint::<f32, i8>(x) }
impl Add<i8, f32, f32> { fn add(a: i8,  b: f32) -> f32 = Add<f32, f32, f32>::add(Convert<i8, f32>::into(a), b) }
impl Add<f32, i8, f32> { fn add(a: f32, b: i8)  -> f32 = Add<f32, f32, f32>::add(a, Convert<i8, f32>::into(b)) }

trait Sub<A, B, R> {
   fn sub(a: A, b: B) -> R
}

impl Sub<i8,  i8,  i8>  { fn sub(a: i8,  b: i8)  -> i8  = Floor::isub::<i8>(a, b) }
impl Sub<i16, i16, i16> { fn sub(a: i16, b: i16) -> i16 = Floor::isub::<i16>(a, b) }
impl Sub<i32, i32, i32> { fn sub(a: i32, b: i32) -> i32 = Floor::isub::<i32>(a, b) }
impl Sub<i64, i64, i64> { fn sub(a: i64, b: i64) -> i64 = Floor::isub::<i64>(a, b) }
impl Sub<u8,  u8,  u8>  { fn sub(a: u8,  b: u8)  -> u8  = Floor::isub::<u8>(a, b) }
impl Sub<byte, byte, byte> { fn sub(a: byte, b: byte) -> byte = Floor::isub::<byte>(a, b) }
impl Sub<u16, u16, u16> { fn sub(a: u16, b: u16) -> u16 = Floor::isub::<u16>(a, b) }
impl Sub<u32, u32, u32> { fn sub(a: u32, b: u32) -> u32 = Floor::isub::<u32>(a, b) }
impl Sub<u64, u64, u64> { fn sub(a: u64, b: u64) -> u64 = Floor::isub::<u64>(a, b) }
impl Sub<f8,  f8,  f8>  { fn sub(a: f8,  b: f8)  -> f8  = Floor::fsub::<f8>(a, b) }
impl Sub<f16, f16, f16> { fn sub(a: f16, b: f16) -> f16 = Floor::fsub::<f16>(a, b) }
impl Sub<f32, f32, f32> { fn sub(a: f32, b: f32) -> f32 = Floor::fsub::<f32>(a, b) }
impl Sub<f64, f64, f64> { fn sub(a: f64, b: f64) -> f64 = Floor::fsub::<f64>(a, b) }

trait Mul<A, B, R> {
   fn mul(a: A, b: B) -> R
}

impl Mul<i8,  i8,  i8>  { fn mul(a: i8,  b: i8)  -> i8  = Floor::imul::<i8>(a, b) }
impl Mul<i16, i16, i16> { fn mul(a: i16, b: i16) -> i16 = Floor::imul::<i16>(a, b) }
impl Mul<i32, i32, i32> { fn mul(a: i32, b: i32) -> i32 = Floor::imul::<i32>(a, b) }
impl Mul<i64, i64, i64> { fn mul(a: i64, b: i64) -> i64 = Floor::imul::<i64>(a, b) }
impl Mul<u8,  u8,  u8>  { fn mul(a: u8,  b: u8)  -> u8  = Floor::imul::<u8>(a, b) }
impl Mul<byte, byte, byte> { fn mul(a: byte, b: byte) -> byte = Floor::imul::<byte>(a, b) }
impl Mul<u16, u16, u16> { fn mul(a: u16, b: u16) -> u16 = Floor::imul::<u16>(a, b) }
impl Mul<u32, u32, u32> { fn mul(a: u32, b: u32) -> u32 = Floor::imul::<u32>(a, b) }
impl Mul<u64, u64, u64> { fn mul(a: u64, b: u64) -> u64 = Floor::imul::<u64>(a, b) }
impl Mul<f8,  f8,  f8>  { fn mul(a: f8,  b: f8)  -> f8  = Floor::fmul::<f8>(a, b) }
impl Mul<f16, f16, f16> { fn mul(a: f16, b: f16) -> f16 = Floor::fmul::<f16>(a, b) }
impl Mul<f32, f32, f32> { fn mul(a: f32, b: f32) -> f32 = Floor::fmul::<f32>(a, b) }
impl Mul<f64, f64, f64> { fn mul(a: f64, b: f64) -> f64 = Floor::fmul::<f64>(a, b) }

// ═══════════════════════════════════════════════════════════════════════════
//  Divide & remainder — HERE the type picks a different leaf (signed vs unsigned)
// ═══════════════════════════════════════════════════════════════════════════

trait Div<A, B, R> {
   fn div(a: A, b: B) -> R
}

impl Div<i8,  i8,  i8>  { fn div(a: i8,  b: i8)  -> i8  = Floor::sdiv::<i8>(a, b) }   // signed → sdiv
impl Div<i16, i16, i16> { fn div(a: i16, b: i16) -> i16 = Floor::sdiv::<i16>(a, b) }
impl Div<i32, i32, i32> { fn div(a: i32, b: i32) -> i32 = Floor::sdiv::<i32>(a, b) }
impl Div<i64, i64, i64> { fn div(a: i64, b: i64) -> i64 = Floor::sdiv::<i64>(a, b) }
impl Div<u8,  u8,  u8>  { fn div(a: u8,  b: u8)  -> u8  = Floor::udiv::<u8>(a, b) }   // unsigned → udiv
impl Div<byte, byte, byte> { fn div(a: byte, b: byte) -> byte = Floor::udiv::<byte>(a, b) }   // unsigned → udiv
impl Div<u16, u16, u16> { fn div(a: u16, b: u16) -> u16 = Floor::udiv::<u16>(a, b) }
impl Div<u32, u32, u32> { fn div(a: u32, b: u32) -> u32 = Floor::udiv::<u32>(a, b) }
impl Div<u64, u64, u64> { fn div(a: u64, b: u64) -> u64 = Floor::udiv::<u64>(a, b) }
impl Div<f8,  f8,  f8>  { fn div(a: f8,  b: f8)  -> f8  = Floor::fdiv::<f8>(a, b) }   // float → fdiv
impl Div<f16, f16, f16> { fn div(a: f16, b: f16) -> f16 = Floor::fdiv::<f16>(a, b) }
impl Div<f32, f32, f32> { fn div(a: f32, b: f32) -> f32 = Floor::fdiv::<f32>(a, b) }
impl Div<f64, f64, f64> { fn div(a: f64, b: f64) -> f64 = Floor::fdiv::<f64>(a, b) }

// `%` is integer-only — there is no float remainder leaf (plan_values_02 §4b).
trait Rem<A, B, R> {
   fn rem(a: A, b: B) -> R
}

impl Rem<i8,  i8,  i8>  { fn rem(a: i8,  b: i8)  -> i8  = Floor::srem::<i8>(a, b) }   // signed → srem
impl Rem<i16, i16, i16> { fn rem(a: i16, b: i16) -> i16 = Floor::srem::<i16>(a, b) }
impl Rem<i32, i32, i32> { fn rem(a: i32, b: i32) -> i32 = Floor::srem::<i32>(a, b) }
impl Rem<i64, i64, i64> { fn rem(a: i64, b: i64) -> i64 = Floor::srem::<i64>(a, b) }
impl Rem<u8,  u8,  u8>  { fn rem(a: u8,  b: u8)  -> u8  = Floor::urem::<u8>(a, b) }   // unsigned → urem
impl Rem<byte, byte, byte> { fn rem(a: byte, b: byte) -> byte = Floor::urem::<byte>(a, b) }   // unsigned → urem
impl Rem<u16, u16, u16> { fn rem(a: u16, b: u16) -> u16 = Floor::urem::<u16>(a, b) }
impl Rem<u32, u32, u32> { fn rem(a: u32, b: u32) -> u32 = Floor::urem::<u32>(a, b) }
impl Rem<u64, u64, u64> { fn rem(a: u64, b: u64) -> u64 = Floor::urem::<u64>(a, b) }

// ═══════════════════════════════════════════════════════════════════════════
//  Unary negate — `-a`. Integer `ineg` is sign-blind (unsigned wraps, two's
//  complement — total, no guard); floats use `fneg`. Unary ops are `<T>`.
// ═══════════════════════════════════════════════════════════════════════════

trait Neg<T> {
   fn neg(a: T) -> T
}

impl Neg<i8>  { fn neg(a: i8)  -> i8  = Floor::ineg::<i8>(a) }
impl Neg<i16> { fn neg(a: i16) -> i16 = Floor::ineg::<i16>(a) }
impl Neg<i32> { fn neg(a: i32) -> i32 = Floor::ineg::<i32>(a) }
impl Neg<i64> { fn neg(a: i64) -> i64 = Floor::ineg::<i64>(a) }
impl Neg<u8>  { fn neg(a: u8)  -> u8  = Floor::ineg::<u8>(a) }
impl Neg<byte> { fn neg(a: byte) -> byte = Floor::ineg::<byte>(a) }
impl Neg<u16> { fn neg(a: u16) -> u16 = Floor::ineg::<u16>(a) }
impl Neg<u32> { fn neg(a: u32) -> u32 = Floor::ineg::<u32>(a) }
impl Neg<u64> { fn neg(a: u64) -> u64 = Floor::ineg::<u64>(a) }
impl Neg<f8>  { fn neg(a: f8)  -> f8  = Floor::fneg::<f8>(a) }
impl Neg<f16> { fn neg(a: f16) -> f16 = Floor::fneg::<f16>(a) }
impl Neg<f32> { fn neg(a: f32) -> f32 = Floor::fneg::<f32>(a) }
impl Neg<f64> { fn neg(a: f64) -> f64 = Floor::fneg::<f64>(a) }

// ═══════════════════════════════════════════════════════════════════════════
//  Equality — `==` / `!=`. `Equals<T>` is HOMOGENEOUS (the strict-in boundary,
//  plan_traits §1a), so the key fills ONE slot. eq/ne are sign-blind (`ieq`/`ine`);
//  every int-repr type (incl. Char, Bool, bit) uses them; floats use `feq`/`fne`.
// ═══════════════════════════════════════════════════════════════════════════

trait Equals<T> {
   fn equals(a: T, b: T)     -> Bool
   fn not_equals(a: T, b: T) -> Bool
}

impl Equals<i8>   { fn equals(a: i8,   b: i8)   -> Bool = Floor::ieq::<i8>(a, b)   fn not_equals(a: i8,   b: i8)   -> Bool = Floor::ine::<i8>(a, b) }
impl Equals<i16>  { fn equals(a: i16,  b: i16)  -> Bool = Floor::ieq::<i16>(a, b)   fn not_equals(a: i16,  b: i16)  -> Bool = Floor::ine::<i16>(a, b) }
impl Equals<i32>  { fn equals(a: i32,  b: i32)  -> Bool = Floor::ieq::<i32>(a, b)   fn not_equals(a: i32,  b: i32)  -> Bool = Floor::ine::<i32>(a, b) }
impl Equals<i64>  { fn equals(a: i64,  b: i64)  -> Bool = Floor::ieq::<i64>(a, b)   fn not_equals(a: i64,  b: i64)  -> Bool = Floor::ine::<i64>(a, b) }
impl Equals<u8>   { fn equals(a: u8,   b: u8)   -> Bool = Floor::ieq::<u8>(a, b)   fn not_equals(a: u8,   b: u8)   -> Bool = Floor::ine::<u8>(a, b) }
impl Equals<byte> { fn equals(a: byte, b: byte) -> Bool = Floor::ieq::<byte>(a, b)   fn not_equals(a: byte, b: byte) -> Bool = Floor::ine::<byte>(a, b) }
impl Equals<u16>  { fn equals(a: u16,  b: u16)  -> Bool = Floor::ieq::<u16>(a, b)   fn not_equals(a: u16,  b: u16)  -> Bool = Floor::ine::<u16>(a, b) }
impl Equals<u32>  { fn equals(a: u32,  b: u32)  -> Bool = Floor::ieq::<u32>(a, b)   fn not_equals(a: u32,  b: u32)  -> Bool = Floor::ine::<u32>(a, b) }
impl Equals<u64>  { fn equals(a: u64,  b: u64)  -> Bool = Floor::ieq::<u64>(a, b)   fn not_equals(a: u64,  b: u64)  -> Bool = Floor::ine::<u64>(a, b) }
impl Equals<Char> { fn equals(a: Char, b: Char) -> Bool = Floor::ieq::<Char>(a, b)   fn not_equals(a: Char, b: Char) -> Bool = Floor::ine::<Char>(a, b) }
impl Equals<Bool> { fn equals(a: Bool, b: Bool) -> Bool = Floor::ieq::<Bool>(a, b)   fn not_equals(a: Bool, b: Bool) -> Bool = Floor::ine::<Bool>(a, b) }
impl Equals<bit>  { fn equals(a: bit,  b: bit)  -> Bool = Floor::ieq::<bit>(a, b)   fn not_equals(a: bit,  b: bit)  -> Bool = Floor::ine::<bit>(a, b) }
impl Equals<f8>   { fn equals(a: f8,   b: f8)   -> Bool = Floor::feq::<f8>(a, b)   fn not_equals(a: f8,   b: f8)   -> Bool = Floor::fne::<f8>(a, b) }
impl Equals<f16>  { fn equals(a: f16,  b: f16)  -> Bool = Floor::feq::<f16>(a, b)   fn not_equals(a: f16,  b: f16)  -> Bool = Floor::fne::<f16>(a, b) }
impl Equals<f32>  { fn equals(a: f32,  b: f32)  -> Bool = Floor::feq::<f32>(a, b)   fn not_equals(a: f32,  b: f32)  -> Bool = Floor::fne::<f32>(a, b) }
impl Equals<f64>  { fn equals(a: f64,  b: f64)  -> Bool = Floor::feq::<f64>(a, b)   fn not_equals(a: f64,  b: f64)  -> Bool = Floor::fne::<f64>(a, b) }

// String equality in PURE CkLang (operators B2): equal LENGTHS and then equal
// BYTES (the `Bytes::byte_eq` loop). `&&` short-circuits, so a length mismatch
// never runs the byte compare. `not_equals` is the negation — the `!` operator
// (`Not<Bool>`). This is the real value-equality byte compare the codegen assert
// tier used to own, now expressed over the floor like every other operator.
impl Equals<String<n>> {
   fn equals(a: String, b: String) -> Bool =
      Bytes::str_len(a) == Bytes::str_len(b) && Bytes::byte_eq(Bytes::of_str(a), Bytes::of_str(b), Bytes::str_len(a))
   fn not_equals(a: String, b: String) -> Bool =
      !(Bytes::str_len(a) == Bytes::str_len(b) && Bytes::byte_eq(Bytes::of_str(a), Bytes::of_str(b), Bytes::str_len(a)))
}

// ═══════════════════════════════════════════════════════════════════════════
//  Ordering — `<` `<=` `>` `>=`. `Ord<T>` is HOMOGENEOUS. THE signedness split:
//  signed → s-leaves, unsigned → u-leaves, float → f-leaves. Char orders by
//  codepoint (unsigned).
// ═══════════════════════════════════════════════════════════════════════════

trait Ord<T> {
   fn lt(a: T, b: T) -> Bool
   fn le(a: T, b: T) -> Bool
   fn gt(a: T, b: T) -> Bool
   fn ge(a: T, b: T) -> Bool
}

impl Ord<i8> {
   fn lt(a: i8, b: i8) -> Bool = Floor::slt::<i8>(a, b)
   fn le(a: i8, b: i8) -> Bool = Floor::sle::<i8>(a, b)
   fn gt(a: i8, b: i8) -> Bool = Floor::sgt::<i8>(a, b)
   fn ge(a: i8, b: i8) -> Bool = Floor::sge::<i8>(a, b)
}
impl Ord<i16> {
   fn lt(a: i16, b: i16) -> Bool = Floor::slt::<i16>(a, b)
   fn le(a: i16, b: i16) -> Bool = Floor::sle::<i16>(a, b)
   fn gt(a: i16, b: i16) -> Bool = Floor::sgt::<i16>(a, b)
   fn ge(a: i16, b: i16) -> Bool = Floor::sge::<i16>(a, b)
}
impl Ord<i32> {
   fn lt(a: i32, b: i32) -> Bool = Floor::slt::<i32>(a, b)
   fn le(a: i32, b: i32) -> Bool = Floor::sle::<i32>(a, b)
   fn gt(a: i32, b: i32) -> Bool = Floor::sgt::<i32>(a, b)
   fn ge(a: i32, b: i32) -> Bool = Floor::sge::<i32>(a, b)
}
impl Ord<i64> {
   fn lt(a: i64, b: i64) -> Bool = Floor::slt::<i64>(a, b)
   fn le(a: i64, b: i64) -> Bool = Floor::sle::<i64>(a, b)
   fn gt(a: i64, b: i64) -> Bool = Floor::sgt::<i64>(a, b)
   fn ge(a: i64, b: i64) -> Bool = Floor::sge::<i64>(a, b)
}
impl Ord<u8> {
   fn lt(a: u8, b: u8) -> Bool = Floor::ult::<u8>(a, b)
   fn le(a: u8, b: u8) -> Bool = Floor::ule::<u8>(a, b)
   fn gt(a: u8, b: u8) -> Bool = Floor::ugt::<u8>(a, b)
   fn ge(a: u8, b: u8) -> Bool = Floor::uge::<u8>(a, b)
}
impl Ord<byte> {
   fn lt(a: byte, b: byte) -> Bool = Floor::ult::<byte>(a, b)
   fn le(a: byte, b: byte) -> Bool = Floor::ule::<byte>(a, b)
   fn gt(a: byte, b: byte) -> Bool = Floor::ugt::<byte>(a, b)
   fn ge(a: byte, b: byte) -> Bool = Floor::uge::<byte>(a, b)
}
impl Ord<u16> {
   fn lt(a: u16, b: u16) -> Bool = Floor::ult::<u16>(a, b)
   fn le(a: u16, b: u16) -> Bool = Floor::ule::<u16>(a, b)
   fn gt(a: u16, b: u16) -> Bool = Floor::ugt::<u16>(a, b)
   fn ge(a: u16, b: u16) -> Bool = Floor::uge::<u16>(a, b)
}
impl Ord<u32> {
   fn lt(a: u32, b: u32) -> Bool = Floor::ult::<u32>(a, b)
   fn le(a: u32, b: u32) -> Bool = Floor::ule::<u32>(a, b)
   fn gt(a: u32, b: u32) -> Bool = Floor::ugt::<u32>(a, b)
   fn ge(a: u32, b: u32) -> Bool = Floor::uge::<u32>(a, b)
}
impl Ord<u64> {
   fn lt(a: u64, b: u64) -> Bool = Floor::ult::<u64>(a, b)
   fn le(a: u64, b: u64) -> Bool = Floor::ule::<u64>(a, b)
   fn gt(a: u64, b: u64) -> Bool = Floor::ugt::<u64>(a, b)
   fn ge(a: u64, b: u64) -> Bool = Floor::uge::<u64>(a, b)
}
impl Ord<Char> {                                    // codepoints are non-negative → unsigned
   fn lt(a: Char, b: Char) -> Bool = Floor::ult::<Char>(a, b)
   fn le(a: Char, b: Char) -> Bool = Floor::ule::<Char>(a, b)
   fn gt(a: Char, b: Char) -> Bool = Floor::ugt::<Char>(a, b)
   fn ge(a: Char, b: Char) -> Bool = Floor::uge::<Char>(a, b)
}
impl Ord<Bool> {                                    // false < true — the 0 < 1 of its u8 word
   fn lt(a: Bool, b: Bool) -> Bool = Floor::ult::<Bool>(a, b)
   fn le(a: Bool, b: Bool) -> Bool = Floor::ule::<Bool>(a, b)
   fn gt(a: Bool, b: Bool) -> Bool = Floor::ugt::<Bool>(a, b)
   fn ge(a: Bool, b: Bool) -> Bool = Floor::uge::<Bool>(a, b)
}
impl Ord<bit> {                                     // 0 < 1 — unsigned over the 1-bit word
   fn lt(a: bit, b: bit) -> Bool = Floor::ult::<bit>(a, b)
   fn le(a: bit, b: bit) -> Bool = Floor::ule::<bit>(a, b)
   fn gt(a: bit, b: bit) -> Bool = Floor::ugt::<bit>(a, b)
   fn ge(a: bit, b: bit) -> Bool = Floor::uge::<bit>(a, b)
}
impl Ord<f8> {
   fn lt(a: f8, b: f8) -> Bool = Floor::flt::<f8>(a, b)
   fn le(a: f8, b: f8) -> Bool = Floor::fle::<f8>(a, b)
   fn gt(a: f8, b: f8) -> Bool = Floor::fgt::<f8>(a, b)
   fn ge(a: f8, b: f8) -> Bool = Floor::fge::<f8>(a, b)
}
impl Ord<f16> {
   fn lt(a: f16, b: f16) -> Bool = Floor::flt::<f16>(a, b)
   fn le(a: f16, b: f16) -> Bool = Floor::fle::<f16>(a, b)
   fn gt(a: f16, b: f16) -> Bool = Floor::fgt::<f16>(a, b)
   fn ge(a: f16, b: f16) -> Bool = Floor::fge::<f16>(a, b)
}
impl Ord<f32> {
   fn lt(a: f32, b: f32) -> Bool = Floor::flt::<f32>(a, b)
   fn le(a: f32, b: f32) -> Bool = Floor::fle::<f32>(a, b)
   fn gt(a: f32, b: f32) -> Bool = Floor::fgt::<f32>(a, b)
   fn ge(a: f32, b: f32) -> Bool = Floor::fge::<f32>(a, b)
}
impl Ord<f64> {
   fn lt(a: f64, b: f64) -> Bool = Floor::flt::<f64>(a, b)
   fn le(a: f64, b: f64) -> Bool = Floor::fle::<f64>(a, b)
   fn gt(a: f64, b: f64) -> Bool = Floor::fgt::<f64>(a, b)
   fn ge(a: f64, b: f64) -> Bool = Floor::fge::<f64>(a, b)
}

// ═══════════════════════════════════════════════════════════════════════════
//  Bitwise — `&` `|` `^` `~`. `Op<A, B, R>` like the other binary ops; sign-blind
//  over the integer / bit families. Impls are the homogeneous diagonal.
// ═══════════════════════════════════════════════════════════════════════════

trait BitAnd<A, B, R> {
   fn band(a: A, b: B) -> R
}

impl BitAnd<i8,  i8,  i8>  { fn band(a: i8,  b: i8)  -> i8  = Floor::band::<i8>(a, b) }
impl BitAnd<i16, i16, i16> { fn band(a: i16, b: i16) -> i16 = Floor::band::<i16>(a, b) }
impl BitAnd<i32, i32, i32> { fn band(a: i32, b: i32) -> i32 = Floor::band::<i32>(a, b) }
impl BitAnd<i64, i64, i64> { fn band(a: i64, b: i64) -> i64 = Floor::band::<i64>(a, b) }
impl BitAnd<u8,  u8,  u8>  { fn band(a: u8,  b: u8)  -> u8  = Floor::band::<u8>(a, b) }
impl BitAnd<byte, byte, byte> { fn band(a: byte, b: byte) -> byte = Floor::band::<byte>(a, b) }
impl BitAnd<u16, u16, u16> { fn band(a: u16, b: u16) -> u16 = Floor::band::<u16>(a, b) }
impl BitAnd<u32, u32, u32> { fn band(a: u32, b: u32) -> u32 = Floor::band::<u32>(a, b) }
impl BitAnd<u64, u64, u64> { fn band(a: u64, b: u64) -> u64 = Floor::band::<u64>(a, b) }
impl BitAnd<bit, bit, bit> { fn band(a: bit, b: bit) -> bit = Floor::band::<bit>(a, b) }

trait BitOr<A, B, R> {
   fn bor(a: A, b: B) -> R
}

impl BitOr<i8,  i8,  i8>  { fn bor(a: i8,  b: i8)  -> i8  = Floor::bor::<i8>(a, b) }
impl BitOr<i16, i16, i16> { fn bor(a: i16, b: i16) -> i16 = Floor::bor::<i16>(a, b) }
impl BitOr<i32, i32, i32> { fn bor(a: i32, b: i32) -> i32 = Floor::bor::<i32>(a, b) }
impl BitOr<i64, i64, i64> { fn bor(a: i64, b: i64) -> i64 = Floor::bor::<i64>(a, b) }
impl BitOr<u8,  u8,  u8>  { fn bor(a: u8,  b: u8)  -> u8  = Floor::bor::<u8>(a, b) }
impl BitOr<byte, byte, byte> { fn bor(a: byte, b: byte) -> byte = Floor::bor::<byte>(a, b) }
impl BitOr<u16, u16, u16> { fn bor(a: u16, b: u16) -> u16 = Floor::bor::<u16>(a, b) }
impl BitOr<u32, u32, u32> { fn bor(a: u32, b: u32) -> u32 = Floor::bor::<u32>(a, b) }
impl BitOr<u64, u64, u64> { fn bor(a: u64, b: u64) -> u64 = Floor::bor::<u64>(a, b) }
impl BitOr<bit, bit, bit> { fn bor(a: bit, b: bit) -> bit = Floor::bor::<bit>(a, b) }

trait BitXor<A, B, R> {
   fn bxor(a: A, b: B) -> R
}

impl BitXor<i8,  i8,  i8>  { fn bxor(a: i8,  b: i8)  -> i8  = Floor::bxor::<i8>(a, b) }
impl BitXor<i16, i16, i16> { fn bxor(a: i16, b: i16) -> i16 = Floor::bxor::<i16>(a, b) }
impl BitXor<i32, i32, i32> { fn bxor(a: i32, b: i32) -> i32 = Floor::bxor::<i32>(a, b) }
impl BitXor<i64, i64, i64> { fn bxor(a: i64, b: i64) -> i64 = Floor::bxor::<i64>(a, b) }
impl BitXor<u8,  u8,  u8>  { fn bxor(a: u8,  b: u8)  -> u8  = Floor::bxor::<u8>(a, b) }
impl BitXor<byte, byte, byte> { fn bxor(a: byte, b: byte) -> byte = Floor::bxor::<byte>(a, b) }
impl BitXor<u16, u16, u16> { fn bxor(a: u16, b: u16) -> u16 = Floor::bxor::<u16>(a, b) }
impl BitXor<u32, u32, u32> { fn bxor(a: u32, b: u32) -> u32 = Floor::bxor::<u32>(a, b) }
impl BitXor<u64, u64, u64> { fn bxor(a: u64, b: u64) -> u64 = Floor::bxor::<u64>(a, b) }
impl BitXor<bit, bit, bit> { fn bxor(a: bit, b: bit) -> bit = Floor::bxor::<bit>(a, b) }

trait BitNot<T> {
   fn bnot(a: T) -> T
}

impl BitNot<i8>  { fn bnot(a: i8)  -> i8  = Floor::bnot::<i8>(a) }
impl BitNot<i16> { fn bnot(a: i16) -> i16 = Floor::bnot::<i16>(a) }
impl BitNot<i32> { fn bnot(a: i32) -> i32 = Floor::bnot::<i32>(a) }
impl BitNot<i64> { fn bnot(a: i64) -> i64 = Floor::bnot::<i64>(a) }
impl BitNot<u8>  { fn bnot(a: u8)  -> u8  = Floor::bnot::<u8>(a) }
impl BitNot<byte> { fn bnot(a: byte) -> byte = Floor::bnot::<byte>(a) }
impl BitNot<u16> { fn bnot(a: u16) -> u16 = Floor::bnot::<u16>(a) }
impl BitNot<u32> { fn bnot(a: u32) -> u32 = Floor::bnot::<u32>(a) }
impl BitNot<u64> { fn bnot(a: u64) -> u64 = Floor::bnot::<u64>(a) }
impl BitNot<bit> { fn bnot(a: bit) -> bit = Floor::bnot::<bit>(a) }

// ═══════════════════════════════════════════════════════════════════════════
//  Shifts — `<<` `>>`. `Op<A, B, R>`: the value `A`, the count `B`, result `R`.
//  Left shift is sign-blind (`ishl`); RIGHT shift is the signedness split
//  (arithmetic `sshr` vs logical `ushr`). Impls keep value = count = result.
// ═══════════════════════════════════════════════════════════════════════════

trait Shl<A, B, R> {
   fn shl(a: A, n: B) -> R
}

impl Shl<i8,  i8,  i8>  { fn shl(a: i8,  n: i8)  -> i8  = Floor::ishl::<i8>(a, n) }
impl Shl<i16, i16, i16> { fn shl(a: i16, n: i16) -> i16 = Floor::ishl::<i16>(a, n) }
impl Shl<i32, i32, i32> { fn shl(a: i32, n: i32) -> i32 = Floor::ishl::<i32>(a, n) }
impl Shl<i64, i64, i64> { fn shl(a: i64, n: i64) -> i64 = Floor::ishl::<i64>(a, n) }
impl Shl<u8,  u8,  u8>  { fn shl(a: u8,  n: u8)  -> u8  = Floor::ishl::<u8>(a, n) }
impl Shl<byte, byte, byte> { fn shl(a: byte, n: byte) -> byte = Floor::ishl::<byte>(a, n) }
impl Shl<u16, u16, u16> { fn shl(a: u16, n: u16) -> u16 = Floor::ishl::<u16>(a, n) }
impl Shl<u32, u32, u32> { fn shl(a: u32, n: u32) -> u32 = Floor::ishl::<u32>(a, n) }
impl Shl<u64, u64, u64> { fn shl(a: u64, n: u64) -> u64 = Floor::ishl::<u64>(a, n) }
impl Shl<bit, bit, bit> { fn shl(a: bit, n: bit) -> bit = Floor::ishl::<bit>(a, n) }

trait Shr<A, B, R> {
   fn shr(a: A, n: B) -> R
}

impl Shr<i8,  i8,  i8>  { fn shr(a: i8,  n: i8)  -> i8  = Floor::sshr::<i8>(a, n) }   // signed → arithmetic
impl Shr<i16, i16, i16> { fn shr(a: i16, n: i16) -> i16 = Floor::sshr::<i16>(a, n) }
impl Shr<i32, i32, i32> { fn shr(a: i32, n: i32) -> i32 = Floor::sshr::<i32>(a, n) }
impl Shr<i64, i64, i64> { fn shr(a: i64, n: i64) -> i64 = Floor::sshr::<i64>(a, n) }
impl Shr<u8,  u8,  u8>  { fn shr(a: u8,  n: u8)  -> u8  = Floor::ushr::<u8>(a, n) }   // unsigned → logical
impl Shr<byte, byte, byte> { fn shr(a: byte, n: byte) -> byte = Floor::ushr::<byte>(a, n) }   // unsigned → logical
impl Shr<u16, u16, u16> { fn shr(a: u16, n: u16) -> u16 = Floor::ushr::<u16>(a, n) }
impl Shr<u32, u32, u32> { fn shr(a: u32, n: u32) -> u32 = Floor::ushr::<u32>(a, n) }
impl Shr<u64, u64, u64> { fn shr(a: u64, n: u64) -> u64 = Floor::ushr::<u64>(a, n) }
impl Shr<bit, bit, bit> { fn shr(a: bit, n: bit) -> bit = Floor::ushr::<bit>(a, n) }

// ═══════════════════════════════════════════════════════════════════════════
//  Logical NOT — `!` over Bool. Total and eager (one instruction), so it is an
//  ordinary unary trait, not the branch-tier carve-out `&&`/`||` are. `!a` is
//  `a == false`. `not` is contextual in name position (owner 2026-07-18), so
//  `fn not` is a plain method name here while `not` stays the keyword in
//  expression position — the T-2 omission (debt #31) is CLOSED.
// ═══════════════════════════════════════════════════════════════════════════

trait Not<T> {
   fn not(a: T) -> T
}

impl Not<Bool> { fn not(a: Bool) -> Bool = Floor::ieq::<Bool>(a, false) }

// ═══════════════════════════════════════════════════════════════════════════
//  Declared, impls PENDING (OWNED DIVERGENCE, traits T-2). These four bottom out
//  in CkLang over Memory.* / itoa-dtoa / Div lowering / `String<sa+sb>`
//  arithmetic, none live today — declared so the roster is complete; impls land
//  with their dependency.
// ═══════════════════════════════════════════════════════════════════════════

// `++` — concatenation, on String AND List (same method). NOT `Add`. The impl is
// generic over the size parameter with the result size COMPUTED as the sum; gated
// on the `from_literal` const-eval fork (OQ#25).
trait Concat<A, B, R> {
   fn concat(a: A, b: B) -> R
}

// EXCISED (owner ruling, 2026-08-15): the Alloc-dependent members that
// stood here (Concat impls, the show_* itoa engines and their Show impls,
// Show<Bool>, utf8_text, Show<Char>) are not imported into this tree —
// they acquired regions at run time. They return re-expressed over
// compiler-placed slots, or not at all.

// `pow(base, exp)` — compile-time-constant exponent, unrolled to straight-line
// multiplication (no `iexp`/`fexp` leaf exists). `^` is bitwise xor, never pow.
trait Pow<A, B, R> {
   fn pow(base: A, exp: B) -> R
}

// Explicit unit/currency conversion — `Money<USD>` → `Money<EUR>`. NOT a coercion
// (no machine op; it is arithmetic on a rate). Never implicit.
trait Convert<T, U> {
   fn into(x: T) -> U
}

// `Show::show(x) -> String` — values → strings, per-type CkLang impl, never a
// compiler formatter and never auto-derived. Numeric show is CkLang itoa/dtoa.
trait Show<T> {
   fn show(x: T) -> String
}

// Keep only `s`'s text when `keep` holds, else the EMPTY tail of the same
// region (`len 0`) — the scalar-selection idiom that lets a format choose
// between a group and nothing without a String crossing a `match` arm
// (debt #50, queued: gap_selfhost.md T14). `TimeSpan`'s zero-group omission is built on this.
fn take_if(s: String, keep: Bool) -> String {
   let len = match keep { true -> Bytes::str_len(s) false -> 0 };
   Bytes::as_str(Bytes::of_str(s), len)
}

// `Show<String>` — identity (plan_traits §7): a String already IS its text.
impl Show<String<n>> { fn show(x: String) -> String = x }

// `sizeof::<T>() -> usize` — the ambient compile-time SIZE query (owner,
// 2026-07-22; successor to the old `size_of` leaf that "died with the leaf",
// u8_roundtrip). It is resolvable UNQUALIFIED everywhere (the resolver's
// ambient-`sizeof` fallback, ck_resolve::bodies), and every call FOLDS at
// compile time to `T`'s byte footprint as an `iconst` (computed by the driver
// through the one record-layout law, `ck_types::type_size`; a call never
// survives to a runtime emission). The `T` param appears only in the turbofish
// — a size query takes a width, not a value. This body is a never-emitted
// placeholder: the driver rewrites every call, and a call reaching codegen
// unfolded is a hard error, never this `0`.
fn sizeof<T>() -> usize = 0::usize

// the general error trait
trait Error { hint: String }
