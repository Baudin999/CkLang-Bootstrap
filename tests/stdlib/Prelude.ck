// Prelude.ck — the operator traits this compiler delivers, and the impls whose body is one Floor leaf over integer
// types, f32 or f64, over the i64 inside a Decimal, or over a list. Each declaration but Decimal's and the list's
// `Collection` is copied verbatim from tests/stdlib_parked/Prelude.ck, which keeps the rest.

mod Prelude

// ═══════════════════════════════════════════════════════════════════════════
//  Arithmetic — Add / Sub / Mul share the sign-blind integer leaf
// ═══════════════════════════════════════════════════════════════════════════

trait Add<A, B, R> {
   fn add(a: A, b: B) -> R
}

impl Add<i8,  i8,  i8>  { fn add(a: i8,  b: i8)  -> i8  = Floor::iadd<i8>(a, b) }
impl Add<i16, i16, i16> { fn add(a: i16, b: i16) -> i16 = Floor::iadd<i16>(a, b) }
impl Add<i32, i32, i32> { fn add(a: i32, b: i32) -> i32 = Floor::iadd<i32>(a, b) }
impl Add<i64, i64, i64> { fn add(a: i64, b: i64) -> i64 = Floor::iadd<i64>(a, b) }
impl Add<u8,  u8,  u8>  { fn add(a: u8,  b: u8)  -> u8  = Floor::iadd<u8>(a, b) }
impl Add<byte, byte, byte> { fn add(a: byte, b: byte) -> byte = Floor::iadd<byte>(a, b) }
impl Add<u16, u16, u16> { fn add(a: u16, b: u16) -> u16 = Floor::iadd<u16>(a, b) }
impl Add<u32, u32, u32> { fn add(a: u32, b: u32) -> u32 = Floor::iadd<u32>(a, b) }
impl Add<u64, u64, u64> { fn add(a: u64, b: u64) -> u64 = Floor::iadd<u64>(a, b) }
impl Add<f32, f32, f32> { fn add(a: f32, b: f32) -> f32 = Floor::fadd<f32>(a, b) }
impl Add<f64, f64, f64> { fn add(a: f64, b: f64) -> f64 = Floor::fadd<f64>(a, b) }

trait Sub<A, B, R> {
   fn sub(a: A, b: B) -> R
}

impl Sub<i8,  i8,  i8>  { fn sub(a: i8,  b: i8)  -> i8  = Floor::isub<i8>(a, b) }
impl Sub<i16, i16, i16> { fn sub(a: i16, b: i16) -> i16 = Floor::isub<i16>(a, b) }
impl Sub<i32, i32, i32> { fn sub(a: i32, b: i32) -> i32 = Floor::isub<i32>(a, b) }
impl Sub<i64, i64, i64> { fn sub(a: i64, b: i64) -> i64 = Floor::isub<i64>(a, b) }
impl Sub<u8,  u8,  u8>  { fn sub(a: u8,  b: u8)  -> u8  = Floor::isub<u8>(a, b) }
impl Sub<byte, byte, byte> { fn sub(a: byte, b: byte) -> byte = Floor::isub<byte>(a, b) }
impl Sub<u16, u16, u16> { fn sub(a: u16, b: u16) -> u16 = Floor::isub<u16>(a, b) }
impl Sub<u32, u32, u32> { fn sub(a: u32, b: u32) -> u32 = Floor::isub<u32>(a, b) }
impl Sub<u64, u64, u64> { fn sub(a: u64, b: u64) -> u64 = Floor::isub<u64>(a, b) }
impl Sub<f32, f32, f32> { fn sub(a: f32, b: f32) -> f32 = Floor::fsub<f32>(a, b) }
impl Sub<f64, f64, f64> { fn sub(a: f64, b: f64) -> f64 = Floor::fsub<f64>(a, b) }

trait Mul<A, B, R> {
   fn mul(a: A, b: B) -> R
}

impl Mul<i8,  i8,  i8>  { fn mul(a: i8,  b: i8)  -> i8  = Floor::imul<i8>(a, b) }
impl Mul<i16, i16, i16> { fn mul(a: i16, b: i16) -> i16 = Floor::imul<i16>(a, b) }
impl Mul<i32, i32, i32> { fn mul(a: i32, b: i32) -> i32 = Floor::imul<i32>(a, b) }
impl Mul<i64, i64, i64> { fn mul(a: i64, b: i64) -> i64 = Floor::imul<i64>(a, b) }
impl Mul<u8,  u8,  u8>  { fn mul(a: u8,  b: u8)  -> u8  = Floor::imul<u8>(a, b) }
impl Mul<byte, byte, byte> { fn mul(a: byte, b: byte) -> byte = Floor::imul<byte>(a, b) }
impl Mul<u16, u16, u16> { fn mul(a: u16, b: u16) -> u16 = Floor::imul<u16>(a, b) }
impl Mul<u32, u32, u32> { fn mul(a: u32, b: u32) -> u32 = Floor::imul<u32>(a, b) }
impl Mul<u64, u64, u64> { fn mul(a: u64, b: u64) -> u64 = Floor::imul<u64>(a, b) }
impl Mul<f32, f32, f32> { fn mul(a: f32, b: f32) -> f32 = Floor::fmul<f32>(a, b) }
impl Mul<f64, f64, f64> { fn mul(a: f64, b: f64) -> f64 = Floor::fmul<f64>(a, b) }

// ═══════════════════════════════════════════════════════════════════════════
//  Divide & remainder — HERE the type picks a different leaf (signed vs unsigned)
// ═══════════════════════════════════════════════════════════════════════════

trait Div<A, B, R> {
   fn div(a: A, b: B) -> R
}

impl Div<i8,  i8,  i8>  { fn div(a: i8,  b: i8)  -> i8  = Floor::sdiv<i8>(a, b) }   // signed → sdiv
impl Div<i16, i16, i16> { fn div(a: i16, b: i16) -> i16 = Floor::sdiv<i16>(a, b) }
impl Div<i32, i32, i32> { fn div(a: i32, b: i32) -> i32 = Floor::sdiv<i32>(a, b) }
impl Div<i64, i64, i64> { fn div(a: i64, b: i64) -> i64 = Floor::sdiv<i64>(a, b) }
impl Div<u8,  u8,  u8>  { fn div(a: u8,  b: u8)  -> u8  = Floor::udiv<u8>(a, b) }   // unsigned → udiv
impl Div<byte, byte, byte> { fn div(a: byte, b: byte) -> byte = Floor::udiv<byte>(a, b) }   // unsigned → udiv
impl Div<u16, u16, u16> { fn div(a: u16, b: u16) -> u16 = Floor::udiv<u16>(a, b) }
impl Div<u32, u32, u32> { fn div(a: u32, b: u32) -> u32 = Floor::udiv<u32>(a, b) }
impl Div<u64, u64, u64> { fn div(a: u64, b: u64) -> u64 = Floor::udiv<u64>(a, b) }
impl Div<f32, f32, f32> { fn div(a: f32, b: f32) -> f32 = Floor::fdiv<f32>(a, b) }   // float → fdiv
impl Div<f64, f64, f64> { fn div(a: f64, b: f64) -> f64 = Floor::fdiv<f64>(a, b) }   // float → fdiv

// `rem` is integer-only.
trait Rem<A, B, R> {
   fn remainder(a: A, b: B) -> R
}

impl Rem<i8,  i8,  i8>  { fn remainder(a: i8,  b: i8)  -> i8  = Floor::srem<i8>(a, b) }   // signed → srem
impl Rem<i16, i16, i16> { fn remainder(a: i16, b: i16) -> i16 = Floor::srem<i16>(a, b) }
impl Rem<i32, i32, i32> { fn remainder(a: i32, b: i32) -> i32 = Floor::srem<i32>(a, b) }
impl Rem<i64, i64, i64> { fn remainder(a: i64, b: i64) -> i64 = Floor::srem<i64>(a, b) }
impl Rem<u8,  u8,  u8>  { fn remainder(a: u8,  b: u8)  -> u8  = Floor::urem<u8>(a, b) }   // unsigned → urem
impl Rem<byte, byte, byte> { fn remainder(a: byte, b: byte) -> byte = Floor::urem<byte>(a, b) }   // unsigned → urem
impl Rem<u16, u16, u16> { fn remainder(a: u16, b: u16) -> u16 = Floor::urem<u16>(a, b) }
impl Rem<u32, u32, u32> { fn remainder(a: u32, b: u32) -> u32 = Floor::urem<u32>(a, b) }
impl Rem<u64, u64, u64> { fn remainder(a: u64, b: u64) -> u64 = Floor::urem<u64>(a, b) }

// ═══════════════════════════════════════════════════════════════════════════
//  Unary negate — `-a`, over the signed integer types, f32 and f64. The negation of
//  MIN is past the type, so it raises `Overflow`, and is refused when the value
//  is known. An unsigned type has no `Neg`: it holds no negation. Floats use
//  `fneg`, which flips the sign bit and never raises. Unary ops are `<T>`.
// ═══════════════════════════════════════════════════════════════════════════

trait Neg<T> {
   fn neg(a: T) -> T
}

impl Neg<i8>  { fn neg(a: i8)  -> i8  = Floor::ineg<i8>(a) }
impl Neg<i16> { fn neg(a: i16) -> i16 = Floor::ineg<i16>(a) }
impl Neg<i32> { fn neg(a: i32) -> i32 = Floor::ineg<i32>(a) }
impl Neg<i64> { fn neg(a: i64) -> i64 = Floor::ineg<i64>(a) }
impl Neg<f32> { fn neg(a: f32) -> f32 = Floor::fneg<f32>(a) }
impl Neg<f64> { fn neg(a: f64) -> f64 = Floor::fneg<f64>(a) }

// ═══════════════════════════════════════════════════════════════════════════
//  Square root — `x.sqrt()` over f32 and f64, IEEE 754's correctly rounded
//  squareRoot `fsqrt`: the square root of a float below -0 is a NaN, never a raise.
// ═══════════════════════════════════════════════════════════════════════════

trait SquareRoot<T> {
   fn sqrt(a: T) -> T
}

impl SquareRoot<f32> { fn sqrt(a: f32) -> f32 = Floor::fsqrt<f32>(a) }
impl SquareRoot<f64> { fn sqrt(a: f64) -> f64 = Floor::fsqrt<f64>(a) }

// ═══════════════════════════════════════════════════════════════════════════
//  Rounding — a float to an `Int`, which loses its fraction, so each is a named
//  function whose name says how, never `::<Int>`: `truncate` toward 0, `floor`
//  down, `ceil` up, and `round` to the nearest, a half away from 0, so 2.5
//  rounds to 3 and -2.5 to -3. A float whose integer is past the `Int`, a NaN
//  and an infinity round to none, and raise `RoundedPastType`.
// ═══════════════════════════════════════════════════════════════════════════

trait Rounding<T> {
   fn truncate(a: T) -> Int
   fn floor(a: T)    -> Int
   fn ceil(a: T)     -> Int
   fn round(a: T)    -> Int
}

impl Rounding<f32> {
   fn truncate(a: f32) -> Int = Floor::ftrunc<f32>(a)
   fn floor(a: f32)    -> Int = Floor::ffloor<f32>(a)
   fn ceil(a: f32)     -> Int = Floor::fceil<f32>(a)
   fn round(a: f32)    -> Int = Floor::fround<f32>(a)
}
impl Rounding<f64> {
   fn truncate(a: f64) -> Int = Floor::ftrunc<f64>(a)
   fn floor(a: f64)    -> Int = Floor::ffloor<f64>(a)
   fn ceil(a: f64)     -> Int = Floor::fceil<f64>(a)
   fn round(a: f64)    -> Int = Floor::fround<f64>(a)
}

// ═══════════════════════════════════════════════════════════════════════════
//  Equality — `==` / `!=`. `Equals<T>` is HOMOGENEOUS (the strict-in
//  boundary), so the key fills ONE slot. eq/ne are sign-blind (`ieq`/`ine`);
//  every int-repr type (incl. Char, Bool, bit) uses them; floats use `feq`/`fne`.
// ═══════════════════════════════════════════════════════════════════════════

trait Equals<T> {
   fn equals(a: T, b: T)     -> Bool
   fn not_equals(a: T, b: T) -> Bool
}

impl Equals<i8>   { fn equals(a: i8,   b: i8)   -> Bool = Floor::ieq<i8>(a, b)   fn not_equals(a: i8,   b: i8)   -> Bool = Floor::ine<i8>(a, b) }
impl Equals<i16>  { fn equals(a: i16,  b: i16)  -> Bool = Floor::ieq<i16>(a, b)   fn not_equals(a: i16,  b: i16)  -> Bool = Floor::ine<i16>(a, b) }
impl Equals<i32>  { fn equals(a: i32,  b: i32)  -> Bool = Floor::ieq<i32>(a, b)   fn not_equals(a: i32,  b: i32)  -> Bool = Floor::ine<i32>(a, b) }
impl Equals<i64>  { fn equals(a: i64,  b: i64)  -> Bool = Floor::ieq<i64>(a, b)   fn not_equals(a: i64,  b: i64)  -> Bool = Floor::ine<i64>(a, b) }
impl Equals<u8>   { fn equals(a: u8,   b: u8)   -> Bool = Floor::ieq<u8>(a, b)   fn not_equals(a: u8,   b: u8)   -> Bool = Floor::ine<u8>(a, b) }
impl Equals<byte> { fn equals(a: byte, b: byte) -> Bool = Floor::ieq<byte>(a, b)   fn not_equals(a: byte, b: byte) -> Bool = Floor::ine<byte>(a, b) }
impl Equals<u16>  { fn equals(a: u16,  b: u16)  -> Bool = Floor::ieq<u16>(a, b)   fn not_equals(a: u16,  b: u16)  -> Bool = Floor::ine<u16>(a, b) }
impl Equals<u32>  { fn equals(a: u32,  b: u32)  -> Bool = Floor::ieq<u32>(a, b)   fn not_equals(a: u32,  b: u32)  -> Bool = Floor::ine<u32>(a, b) }
impl Equals<u64>  { fn equals(a: u64,  b: u64)  -> Bool = Floor::ieq<u64>(a, b)   fn not_equals(a: u64,  b: u64)  -> Bool = Floor::ine<u64>(a, b) }
impl Equals<Char> { fn equals(a: Char, b: Char) -> Bool = Floor::ieq<Char>(a, b)   fn not_equals(a: Char, b: Char) -> Bool = Floor::ine<Char>(a, b) }
impl Equals<Bool> { fn equals(a: Bool, b: Bool) -> Bool = Floor::ieq<Bool>(a, b)   fn not_equals(a: Bool, b: Bool) -> Bool = Floor::ine<Bool>(a, b) }
impl Equals<bit>  { fn equals(a: bit,  b: bit)  -> Bool = Floor::ieq<bit>(a, b)   fn not_equals(a: bit,  b: bit)  -> Bool = Floor::ine<bit>(a, b) }
impl Equals<f32>  { fn equals(a: f32,  b: f32)  -> Bool = Floor::feq<f32>(a, b)   fn not_equals(a: f32,  b: f32)  -> Bool = Floor::fne<f32>(a, b) }
impl Equals<f64>  { fn equals(a: f64,  b: f64)  -> Bool = Floor::feq<f64>(a, b)   fn not_equals(a: f64,  b: f64)  -> Bool = Floor::fne<f64>(a, b) }

// ═══════════════════════════════════════════════════════════════════════════
//  Ordering — `<` `<=` `>` `>=`. `Ord<T>` is HOMOGENEOUS. THE signedness split:
//  signed → s-leaves, unsigned → u-leaves. Char orders by
//  codepoint (unsigned).
// ═══════════════════════════════════════════════════════════════════════════

trait Ord<T> {
   fn lt(a: T, b: T) -> Bool
   fn le(a: T, b: T) -> Bool
   fn gt(a: T, b: T) -> Bool
   fn ge(a: T, b: T) -> Bool
}

impl Ord<i8> {
   fn lt(a: i8, b: i8) -> Bool = Floor::slt<i8>(a, b)
   fn le(a: i8, b: i8) -> Bool = Floor::sle<i8>(a, b)
   fn gt(a: i8, b: i8) -> Bool = Floor::sgt<i8>(a, b)
   fn ge(a: i8, b: i8) -> Bool = Floor::sge<i8>(a, b)
}
impl Ord<i16> {
   fn lt(a: i16, b: i16) -> Bool = Floor::slt<i16>(a, b)
   fn le(a: i16, b: i16) -> Bool = Floor::sle<i16>(a, b)
   fn gt(a: i16, b: i16) -> Bool = Floor::sgt<i16>(a, b)
   fn ge(a: i16, b: i16) -> Bool = Floor::sge<i16>(a, b)
}
impl Ord<i32> {
   fn lt(a: i32, b: i32) -> Bool = Floor::slt<i32>(a, b)
   fn le(a: i32, b: i32) -> Bool = Floor::sle<i32>(a, b)
   fn gt(a: i32, b: i32) -> Bool = Floor::sgt<i32>(a, b)
   fn ge(a: i32, b: i32) -> Bool = Floor::sge<i32>(a, b)
}
impl Ord<i64> {
   fn lt(a: i64, b: i64) -> Bool = Floor::slt<i64>(a, b)
   fn le(a: i64, b: i64) -> Bool = Floor::sle<i64>(a, b)
   fn gt(a: i64, b: i64) -> Bool = Floor::sgt<i64>(a, b)
   fn ge(a: i64, b: i64) -> Bool = Floor::sge<i64>(a, b)
}
impl Ord<u8> {
   fn lt(a: u8, b: u8) -> Bool = Floor::ult<u8>(a, b)
   fn le(a: u8, b: u8) -> Bool = Floor::ule<u8>(a, b)
   fn gt(a: u8, b: u8) -> Bool = Floor::ugt<u8>(a, b)
   fn ge(a: u8, b: u8) -> Bool = Floor::uge<u8>(a, b)
}
impl Ord<byte> {
   fn lt(a: byte, b: byte) -> Bool = Floor::ult<byte>(a, b)
   fn le(a: byte, b: byte) -> Bool = Floor::ule<byte>(a, b)
   fn gt(a: byte, b: byte) -> Bool = Floor::ugt<byte>(a, b)
   fn ge(a: byte, b: byte) -> Bool = Floor::uge<byte>(a, b)
}
impl Ord<u16> {
   fn lt(a: u16, b: u16) -> Bool = Floor::ult<u16>(a, b)
   fn le(a: u16, b: u16) -> Bool = Floor::ule<u16>(a, b)
   fn gt(a: u16, b: u16) -> Bool = Floor::ugt<u16>(a, b)
   fn ge(a: u16, b: u16) -> Bool = Floor::uge<u16>(a, b)
}
impl Ord<u32> {
   fn lt(a: u32, b: u32) -> Bool = Floor::ult<u32>(a, b)
   fn le(a: u32, b: u32) -> Bool = Floor::ule<u32>(a, b)
   fn gt(a: u32, b: u32) -> Bool = Floor::ugt<u32>(a, b)
   fn ge(a: u32, b: u32) -> Bool = Floor::uge<u32>(a, b)
}
impl Ord<u64> {
   fn lt(a: u64, b: u64) -> Bool = Floor::ult<u64>(a, b)
   fn le(a: u64, b: u64) -> Bool = Floor::ule<u64>(a, b)
   fn gt(a: u64, b: u64) -> Bool = Floor::ugt<u64>(a, b)
   fn ge(a: u64, b: u64) -> Bool = Floor::uge<u64>(a, b)
}
impl Ord<Char> {                                    // codepoints are non-negative → unsigned
   fn lt(a: Char, b: Char) -> Bool = Floor::ult<Char>(a, b)
   fn le(a: Char, b: Char) -> Bool = Floor::ule<Char>(a, b)
   fn gt(a: Char, b: Char) -> Bool = Floor::ugt<Char>(a, b)
   fn ge(a: Char, b: Char) -> Bool = Floor::uge<Char>(a, b)
}
impl Ord<Bool> {                                    // false < true — the 0 < 1 of its u8 word
   fn lt(a: Bool, b: Bool) -> Bool = Floor::ult<Bool>(a, b)
   fn le(a: Bool, b: Bool) -> Bool = Floor::ule<Bool>(a, b)
   fn gt(a: Bool, b: Bool) -> Bool = Floor::ugt<Bool>(a, b)
   fn ge(a: Bool, b: Bool) -> Bool = Floor::uge<Bool>(a, b)
}
impl Ord<bit> {                                     // 0 < 1 — unsigned over the 1-bit word
   fn lt(a: bit, b: bit) -> Bool = Floor::ult<bit>(a, b)
   fn le(a: bit, b: bit) -> Bool = Floor::ule<bit>(a, b)
   fn gt(a: bit, b: bit) -> Bool = Floor::ugt<bit>(a, b)
   fn ge(a: bit, b: bit) -> Bool = Floor::uge<bit>(a, b)
}
impl Ord<f32> {
   fn lt(a: f32, b: f32) -> Bool = Floor::flt<f32>(a, b)
   fn le(a: f32, b: f32) -> Bool = Floor::fle<f32>(a, b)
   fn gt(a: f32, b: f32) -> Bool = Floor::fgt<f32>(a, b)
   fn ge(a: f32, b: f32) -> Bool = Floor::fge<f32>(a, b)
}
impl Ord<f64> {
   fn lt(a: f64, b: f64) -> Bool = Floor::flt<f64>(a, b)
   fn le(a: f64, b: f64) -> Bool = Floor::fle<f64>(a, b)
   fn gt(a: f64, b: f64) -> Bool = Floor::fgt<f64>(a, b)
   fn ge(a: f64, b: f64) -> Bool = Floor::fge<f64>(a, b)
}

// ═══════════════════════════════════════════════════════════════════════════
//  Bitwise — `&` `|` `^` `~`. `Op<A, B, R>` like the other binary ops; sign-blind
//  over the integer / bit families. Impls are the homogeneous diagonal.
// ═══════════════════════════════════════════════════════════════════════════

trait BitAnd<A, B, R> {
   fn band(a: A, b: B) -> R
}

impl BitAnd<i8,  i8,  i8>  { fn band(a: i8,  b: i8)  -> i8  = Floor::band<i8>(a, b) }
impl BitAnd<i16, i16, i16> { fn band(a: i16, b: i16) -> i16 = Floor::band<i16>(a, b) }
impl BitAnd<i32, i32, i32> { fn band(a: i32, b: i32) -> i32 = Floor::band<i32>(a, b) }
impl BitAnd<i64, i64, i64> { fn band(a: i64, b: i64) -> i64 = Floor::band<i64>(a, b) }
impl BitAnd<u8,  u8,  u8>  { fn band(a: u8,  b: u8)  -> u8  = Floor::band<u8>(a, b) }
impl BitAnd<byte, byte, byte> { fn band(a: byte, b: byte) -> byte = Floor::band<byte>(a, b) }
impl BitAnd<u16, u16, u16> { fn band(a: u16, b: u16) -> u16 = Floor::band<u16>(a, b) }
impl BitAnd<u32, u32, u32> { fn band(a: u32, b: u32) -> u32 = Floor::band<u32>(a, b) }
impl BitAnd<u64, u64, u64> { fn band(a: u64, b: u64) -> u64 = Floor::band<u64>(a, b) }
impl BitAnd<bit, bit, bit> { fn band(a: bit, b: bit) -> bit = Floor::band<bit>(a, b) }

trait BitOr<A, B, R> {
   fn bor(a: A, b: B) -> R
}

impl BitOr<i8,  i8,  i8>  { fn bor(a: i8,  b: i8)  -> i8  = Floor::bor<i8>(a, b) }
impl BitOr<i16, i16, i16> { fn bor(a: i16, b: i16) -> i16 = Floor::bor<i16>(a, b) }
impl BitOr<i32, i32, i32> { fn bor(a: i32, b: i32) -> i32 = Floor::bor<i32>(a, b) }
impl BitOr<i64, i64, i64> { fn bor(a: i64, b: i64) -> i64 = Floor::bor<i64>(a, b) }
impl BitOr<u8,  u8,  u8>  { fn bor(a: u8,  b: u8)  -> u8  = Floor::bor<u8>(a, b) }
impl BitOr<byte, byte, byte> { fn bor(a: byte, b: byte) -> byte = Floor::bor<byte>(a, b) }
impl BitOr<u16, u16, u16> { fn bor(a: u16, b: u16) -> u16 = Floor::bor<u16>(a, b) }
impl BitOr<u32, u32, u32> { fn bor(a: u32, b: u32) -> u32 = Floor::bor<u32>(a, b) }
impl BitOr<u64, u64, u64> { fn bor(a: u64, b: u64) -> u64 = Floor::bor<u64>(a, b) }
impl BitOr<bit, bit, bit> { fn bor(a: bit, b: bit) -> bit = Floor::bor<bit>(a, b) }

trait BitXor<A, B, R> {
   fn bxor(a: A, b: B) -> R
}

impl BitXor<i8,  i8,  i8>  { fn bxor(a: i8,  b: i8)  -> i8  = Floor::bxor<i8>(a, b) }
impl BitXor<i16, i16, i16> { fn bxor(a: i16, b: i16) -> i16 = Floor::bxor<i16>(a, b) }
impl BitXor<i32, i32, i32> { fn bxor(a: i32, b: i32) -> i32 = Floor::bxor<i32>(a, b) }
impl BitXor<i64, i64, i64> { fn bxor(a: i64, b: i64) -> i64 = Floor::bxor<i64>(a, b) }
impl BitXor<u8,  u8,  u8>  { fn bxor(a: u8,  b: u8)  -> u8  = Floor::bxor<u8>(a, b) }
impl BitXor<byte, byte, byte> { fn bxor(a: byte, b: byte) -> byte = Floor::bxor<byte>(a, b) }
impl BitXor<u16, u16, u16> { fn bxor(a: u16, b: u16) -> u16 = Floor::bxor<u16>(a, b) }
impl BitXor<u32, u32, u32> { fn bxor(a: u32, b: u32) -> u32 = Floor::bxor<u32>(a, b) }
impl BitXor<u64, u64, u64> { fn bxor(a: u64, b: u64) -> u64 = Floor::bxor<u64>(a, b) }
impl BitXor<bit, bit, bit> { fn bxor(a: bit, b: bit) -> bit = Floor::bxor<bit>(a, b) }

trait BitNot<T> {
   fn bnot(a: T) -> T
}

impl BitNot<i8>  { fn bnot(a: i8)  -> i8  = Floor::bnot<i8>(a) }
impl BitNot<i16> { fn bnot(a: i16) -> i16 = Floor::bnot<i16>(a) }
impl BitNot<i32> { fn bnot(a: i32) -> i32 = Floor::bnot<i32>(a) }
impl BitNot<i64> { fn bnot(a: i64) -> i64 = Floor::bnot<i64>(a) }
impl BitNot<u8>  { fn bnot(a: u8)  -> u8  = Floor::bnot<u8>(a) }
impl BitNot<byte> { fn bnot(a: byte) -> byte = Floor::bnot<byte>(a) }
impl BitNot<u16> { fn bnot(a: u16) -> u16 = Floor::bnot<u16>(a) }
impl BitNot<u32> { fn bnot(a: u32) -> u32 = Floor::bnot<u32>(a) }
impl BitNot<u64> { fn bnot(a: u64) -> u64 = Floor::bnot<u64>(a) }
impl BitNot<bit> { fn bnot(a: bit) -> bit = Floor::bnot<bit>(a) }

// ═══════════════════════════════════════════════════════════════════════════
//  Shifts — `<<` `>>`. `Op<A, B, R>`: the value `A`, the count `B`, result `R`.
//  Left shift is sign-blind (`ishl`); RIGHT shift is the signedness split
//  (arithmetic `sshr` vs logical `ushr`). The count is any integer type, one
//  impl per value and count; the result is the value's type.
// ═══════════════════════════════════════════════════════════════════════════

trait Shl<A, B, R> {
   fn shl(a: A, n: B) -> R
}

impl Shl<i8,   i8,   i8>  { fn shl(a: i8,   n: i8)   -> i8   = Floor::ishl<i8, i8>(a, n) }
impl Shl<i8,   i16,  i8>  { fn shl(a: i8,   n: i16)  -> i8   = Floor::ishl<i8, i16>(a, n) }
impl Shl<i8,   i32,  i8>  { fn shl(a: i8,   n: i32)  -> i8   = Floor::ishl<i8, i32>(a, n) }
impl Shl<i8,   i64,  i8>  { fn shl(a: i8,   n: i64)  -> i8   = Floor::ishl<i8, i64>(a, n) }
impl Shl<i8,   u8,   i8>  { fn shl(a: i8,   n: u8)   -> i8   = Floor::ishl<i8, u8>(a, n) }
impl Shl<i8,   byte, i8>  { fn shl(a: i8,   n: byte) -> i8   = Floor::ishl<i8, byte>(a, n) }
impl Shl<i8,   u16,  i8>  { fn shl(a: i8,   n: u16)  -> i8   = Floor::ishl<i8, u16>(a, n) }
impl Shl<i8,   u32,  i8>  { fn shl(a: i8,   n: u32)  -> i8   = Floor::ishl<i8, u32>(a, n) }
impl Shl<i8,   u64,  i8>  { fn shl(a: i8,   n: u64)  -> i8   = Floor::ishl<i8, u64>(a, n) }
impl Shl<i8,   bit,  i8>  { fn shl(a: i8,   n: bit)  -> i8   = Floor::ishl<i8, bit>(a, n) }

impl Shl<i16,  i8,   i16> { fn shl(a: i16,  n: i8)   -> i16  = Floor::ishl<i16, i8>(a, n) }
impl Shl<i16,  i16,  i16> { fn shl(a: i16,  n: i16)  -> i16  = Floor::ishl<i16, i16>(a, n) }
impl Shl<i16,  i32,  i16> { fn shl(a: i16,  n: i32)  -> i16  = Floor::ishl<i16, i32>(a, n) }
impl Shl<i16,  i64,  i16> { fn shl(a: i16,  n: i64)  -> i16  = Floor::ishl<i16, i64>(a, n) }
impl Shl<i16,  u8,   i16> { fn shl(a: i16,  n: u8)   -> i16  = Floor::ishl<i16, u8>(a, n) }
impl Shl<i16,  byte, i16> { fn shl(a: i16,  n: byte) -> i16  = Floor::ishl<i16, byte>(a, n) }
impl Shl<i16,  u16,  i16> { fn shl(a: i16,  n: u16)  -> i16  = Floor::ishl<i16, u16>(a, n) }
impl Shl<i16,  u32,  i16> { fn shl(a: i16,  n: u32)  -> i16  = Floor::ishl<i16, u32>(a, n) }
impl Shl<i16,  u64,  i16> { fn shl(a: i16,  n: u64)  -> i16  = Floor::ishl<i16, u64>(a, n) }
impl Shl<i16,  bit,  i16> { fn shl(a: i16,  n: bit)  -> i16  = Floor::ishl<i16, bit>(a, n) }

impl Shl<i32,  i8,   i32> { fn shl(a: i32,  n: i8)   -> i32  = Floor::ishl<i32, i8>(a, n) }
impl Shl<i32,  i16,  i32> { fn shl(a: i32,  n: i16)  -> i32  = Floor::ishl<i32, i16>(a, n) }
impl Shl<i32,  i32,  i32> { fn shl(a: i32,  n: i32)  -> i32  = Floor::ishl<i32, i32>(a, n) }
impl Shl<i32,  i64,  i32> { fn shl(a: i32,  n: i64)  -> i32  = Floor::ishl<i32, i64>(a, n) }
impl Shl<i32,  u8,   i32> { fn shl(a: i32,  n: u8)   -> i32  = Floor::ishl<i32, u8>(a, n) }
impl Shl<i32,  byte, i32> { fn shl(a: i32,  n: byte) -> i32  = Floor::ishl<i32, byte>(a, n) }
impl Shl<i32,  u16,  i32> { fn shl(a: i32,  n: u16)  -> i32  = Floor::ishl<i32, u16>(a, n) }
impl Shl<i32,  u32,  i32> { fn shl(a: i32,  n: u32)  -> i32  = Floor::ishl<i32, u32>(a, n) }
impl Shl<i32,  u64,  i32> { fn shl(a: i32,  n: u64)  -> i32  = Floor::ishl<i32, u64>(a, n) }
impl Shl<i32,  bit,  i32> { fn shl(a: i32,  n: bit)  -> i32  = Floor::ishl<i32, bit>(a, n) }

impl Shl<i64,  i8,   i64> { fn shl(a: i64,  n: i8)   -> i64  = Floor::ishl<i64, i8>(a, n) }
impl Shl<i64,  i16,  i64> { fn shl(a: i64,  n: i16)  -> i64  = Floor::ishl<i64, i16>(a, n) }
impl Shl<i64,  i32,  i64> { fn shl(a: i64,  n: i32)  -> i64  = Floor::ishl<i64, i32>(a, n) }
impl Shl<i64,  i64,  i64> { fn shl(a: i64,  n: i64)  -> i64  = Floor::ishl<i64, i64>(a, n) }
impl Shl<i64,  u8,   i64> { fn shl(a: i64,  n: u8)   -> i64  = Floor::ishl<i64, u8>(a, n) }
impl Shl<i64,  byte, i64> { fn shl(a: i64,  n: byte) -> i64  = Floor::ishl<i64, byte>(a, n) }
impl Shl<i64,  u16,  i64> { fn shl(a: i64,  n: u16)  -> i64  = Floor::ishl<i64, u16>(a, n) }
impl Shl<i64,  u32,  i64> { fn shl(a: i64,  n: u32)  -> i64  = Floor::ishl<i64, u32>(a, n) }
impl Shl<i64,  u64,  i64> { fn shl(a: i64,  n: u64)  -> i64  = Floor::ishl<i64, u64>(a, n) }
impl Shl<i64,  bit,  i64> { fn shl(a: i64,  n: bit)  -> i64  = Floor::ishl<i64, bit>(a, n) }

impl Shl<u8,   i8,   u8>  { fn shl(a: u8,   n: i8)   -> u8   = Floor::ishl<u8, i8>(a, n) }
impl Shl<u8,   i16,  u8>  { fn shl(a: u8,   n: i16)  -> u8   = Floor::ishl<u8, i16>(a, n) }
impl Shl<u8,   i32,  u8>  { fn shl(a: u8,   n: i32)  -> u8   = Floor::ishl<u8, i32>(a, n) }
impl Shl<u8,   i64,  u8>  { fn shl(a: u8,   n: i64)  -> u8   = Floor::ishl<u8, i64>(a, n) }
impl Shl<u8,   u8,   u8>  { fn shl(a: u8,   n: u8)   -> u8   = Floor::ishl<u8, u8>(a, n) }
impl Shl<u8,   byte, u8>  { fn shl(a: u8,   n: byte) -> u8   = Floor::ishl<u8, byte>(a, n) }
impl Shl<u8,   u16,  u8>  { fn shl(a: u8,   n: u16)  -> u8   = Floor::ishl<u8, u16>(a, n) }
impl Shl<u8,   u32,  u8>  { fn shl(a: u8,   n: u32)  -> u8   = Floor::ishl<u8, u32>(a, n) }
impl Shl<u8,   u64,  u8>  { fn shl(a: u8,   n: u64)  -> u8   = Floor::ishl<u8, u64>(a, n) }
impl Shl<u8,   bit,  u8>  { fn shl(a: u8,   n: bit)  -> u8   = Floor::ishl<u8, bit>(a, n) }

impl Shl<byte, i8,   byte> { fn shl(a: byte, n: i8)   -> byte = Floor::ishl<byte, i8>(a, n) }
impl Shl<byte, i16,  byte> { fn shl(a: byte, n: i16)  -> byte = Floor::ishl<byte, i16>(a, n) }
impl Shl<byte, i32,  byte> { fn shl(a: byte, n: i32)  -> byte = Floor::ishl<byte, i32>(a, n) }
impl Shl<byte, i64,  byte> { fn shl(a: byte, n: i64)  -> byte = Floor::ishl<byte, i64>(a, n) }
impl Shl<byte, u8,   byte> { fn shl(a: byte, n: u8)   -> byte = Floor::ishl<byte, u8>(a, n) }
impl Shl<byte, byte, byte> { fn shl(a: byte, n: byte) -> byte = Floor::ishl<byte, byte>(a, n) }
impl Shl<byte, u16,  byte> { fn shl(a: byte, n: u16)  -> byte = Floor::ishl<byte, u16>(a, n) }
impl Shl<byte, u32,  byte> { fn shl(a: byte, n: u32)  -> byte = Floor::ishl<byte, u32>(a, n) }
impl Shl<byte, u64,  byte> { fn shl(a: byte, n: u64)  -> byte = Floor::ishl<byte, u64>(a, n) }
impl Shl<byte, bit,  byte> { fn shl(a: byte, n: bit)  -> byte = Floor::ishl<byte, bit>(a, n) }

impl Shl<u16,  i8,   u16> { fn shl(a: u16,  n: i8)   -> u16  = Floor::ishl<u16, i8>(a, n) }
impl Shl<u16,  i16,  u16> { fn shl(a: u16,  n: i16)  -> u16  = Floor::ishl<u16, i16>(a, n) }
impl Shl<u16,  i32,  u16> { fn shl(a: u16,  n: i32)  -> u16  = Floor::ishl<u16, i32>(a, n) }
impl Shl<u16,  i64,  u16> { fn shl(a: u16,  n: i64)  -> u16  = Floor::ishl<u16, i64>(a, n) }
impl Shl<u16,  u8,   u16> { fn shl(a: u16,  n: u8)   -> u16  = Floor::ishl<u16, u8>(a, n) }
impl Shl<u16,  byte, u16> { fn shl(a: u16,  n: byte) -> u16  = Floor::ishl<u16, byte>(a, n) }
impl Shl<u16,  u16,  u16> { fn shl(a: u16,  n: u16)  -> u16  = Floor::ishl<u16, u16>(a, n) }
impl Shl<u16,  u32,  u16> { fn shl(a: u16,  n: u32)  -> u16  = Floor::ishl<u16, u32>(a, n) }
impl Shl<u16,  u64,  u16> { fn shl(a: u16,  n: u64)  -> u16  = Floor::ishl<u16, u64>(a, n) }
impl Shl<u16,  bit,  u16> { fn shl(a: u16,  n: bit)  -> u16  = Floor::ishl<u16, bit>(a, n) }

impl Shl<u32,  i8,   u32> { fn shl(a: u32,  n: i8)   -> u32  = Floor::ishl<u32, i8>(a, n) }
impl Shl<u32,  i16,  u32> { fn shl(a: u32,  n: i16)  -> u32  = Floor::ishl<u32, i16>(a, n) }
impl Shl<u32,  i32,  u32> { fn shl(a: u32,  n: i32)  -> u32  = Floor::ishl<u32, i32>(a, n) }
impl Shl<u32,  i64,  u32> { fn shl(a: u32,  n: i64)  -> u32  = Floor::ishl<u32, i64>(a, n) }
impl Shl<u32,  u8,   u32> { fn shl(a: u32,  n: u8)   -> u32  = Floor::ishl<u32, u8>(a, n) }
impl Shl<u32,  byte, u32> { fn shl(a: u32,  n: byte) -> u32  = Floor::ishl<u32, byte>(a, n) }
impl Shl<u32,  u16,  u32> { fn shl(a: u32,  n: u16)  -> u32  = Floor::ishl<u32, u16>(a, n) }
impl Shl<u32,  u32,  u32> { fn shl(a: u32,  n: u32)  -> u32  = Floor::ishl<u32, u32>(a, n) }
impl Shl<u32,  u64,  u32> { fn shl(a: u32,  n: u64)  -> u32  = Floor::ishl<u32, u64>(a, n) }
impl Shl<u32,  bit,  u32> { fn shl(a: u32,  n: bit)  -> u32  = Floor::ishl<u32, bit>(a, n) }

impl Shl<u64,  i8,   u64> { fn shl(a: u64,  n: i8)   -> u64  = Floor::ishl<u64, i8>(a, n) }
impl Shl<u64,  i16,  u64> { fn shl(a: u64,  n: i16)  -> u64  = Floor::ishl<u64, i16>(a, n) }
impl Shl<u64,  i32,  u64> { fn shl(a: u64,  n: i32)  -> u64  = Floor::ishl<u64, i32>(a, n) }
impl Shl<u64,  i64,  u64> { fn shl(a: u64,  n: i64)  -> u64  = Floor::ishl<u64, i64>(a, n) }
impl Shl<u64,  u8,   u64> { fn shl(a: u64,  n: u8)   -> u64  = Floor::ishl<u64, u8>(a, n) }
impl Shl<u64,  byte, u64> { fn shl(a: u64,  n: byte) -> u64  = Floor::ishl<u64, byte>(a, n) }
impl Shl<u64,  u16,  u64> { fn shl(a: u64,  n: u16)  -> u64  = Floor::ishl<u64, u16>(a, n) }
impl Shl<u64,  u32,  u64> { fn shl(a: u64,  n: u32)  -> u64  = Floor::ishl<u64, u32>(a, n) }
impl Shl<u64,  u64,  u64> { fn shl(a: u64,  n: u64)  -> u64  = Floor::ishl<u64, u64>(a, n) }
impl Shl<u64,  bit,  u64> { fn shl(a: u64,  n: bit)  -> u64  = Floor::ishl<u64, bit>(a, n) }

impl Shl<bit,  i8,   bit> { fn shl(a: bit,  n: i8)   -> bit  = Floor::ishl<bit, i8>(a, n) }
impl Shl<bit,  i16,  bit> { fn shl(a: bit,  n: i16)  -> bit  = Floor::ishl<bit, i16>(a, n) }
impl Shl<bit,  i32,  bit> { fn shl(a: bit,  n: i32)  -> bit  = Floor::ishl<bit, i32>(a, n) }
impl Shl<bit,  i64,  bit> { fn shl(a: bit,  n: i64)  -> bit  = Floor::ishl<bit, i64>(a, n) }
impl Shl<bit,  u8,   bit> { fn shl(a: bit,  n: u8)   -> bit  = Floor::ishl<bit, u8>(a, n) }
impl Shl<bit,  byte, bit> { fn shl(a: bit,  n: byte) -> bit  = Floor::ishl<bit, byte>(a, n) }
impl Shl<bit,  u16,  bit> { fn shl(a: bit,  n: u16)  -> bit  = Floor::ishl<bit, u16>(a, n) }
impl Shl<bit,  u32,  bit> { fn shl(a: bit,  n: u32)  -> bit  = Floor::ishl<bit, u32>(a, n) }
impl Shl<bit,  u64,  bit> { fn shl(a: bit,  n: u64)  -> bit  = Floor::ishl<bit, u64>(a, n) }
impl Shl<bit,  bit,  bit> { fn shl(a: bit,  n: bit)  -> bit  = Floor::ishl<bit, bit>(a, n) }

trait Shr<A, B, R> {
   fn shr(a: A, n: B) -> R
}

impl Shr<i8,   i8,   i8>  { fn shr(a: i8,   n: i8)   -> i8   = Floor::sshr<i8, i8>(a, n) }
impl Shr<i8,   i16,  i8>  { fn shr(a: i8,   n: i16)  -> i8   = Floor::sshr<i8, i16>(a, n) }
impl Shr<i8,   i32,  i8>  { fn shr(a: i8,   n: i32)  -> i8   = Floor::sshr<i8, i32>(a, n) }
impl Shr<i8,   i64,  i8>  { fn shr(a: i8,   n: i64)  -> i8   = Floor::sshr<i8, i64>(a, n) }
impl Shr<i8,   u8,   i8>  { fn shr(a: i8,   n: u8)   -> i8   = Floor::sshr<i8, u8>(a, n) }
impl Shr<i8,   byte, i8>  { fn shr(a: i8,   n: byte) -> i8   = Floor::sshr<i8, byte>(a, n) }
impl Shr<i8,   u16,  i8>  { fn shr(a: i8,   n: u16)  -> i8   = Floor::sshr<i8, u16>(a, n) }
impl Shr<i8,   u32,  i8>  { fn shr(a: i8,   n: u32)  -> i8   = Floor::sshr<i8, u32>(a, n) }
impl Shr<i8,   u64,  i8>  { fn shr(a: i8,   n: u64)  -> i8   = Floor::sshr<i8, u64>(a, n) }
impl Shr<i8,   bit,  i8>  { fn shr(a: i8,   n: bit)  -> i8   = Floor::sshr<i8, bit>(a, n) }

impl Shr<i16,  i8,   i16> { fn shr(a: i16,  n: i8)   -> i16  = Floor::sshr<i16, i8>(a, n) }
impl Shr<i16,  i16,  i16> { fn shr(a: i16,  n: i16)  -> i16  = Floor::sshr<i16, i16>(a, n) }
impl Shr<i16,  i32,  i16> { fn shr(a: i16,  n: i32)  -> i16  = Floor::sshr<i16, i32>(a, n) }
impl Shr<i16,  i64,  i16> { fn shr(a: i16,  n: i64)  -> i16  = Floor::sshr<i16, i64>(a, n) }
impl Shr<i16,  u8,   i16> { fn shr(a: i16,  n: u8)   -> i16  = Floor::sshr<i16, u8>(a, n) }
impl Shr<i16,  byte, i16> { fn shr(a: i16,  n: byte) -> i16  = Floor::sshr<i16, byte>(a, n) }
impl Shr<i16,  u16,  i16> { fn shr(a: i16,  n: u16)  -> i16  = Floor::sshr<i16, u16>(a, n) }
impl Shr<i16,  u32,  i16> { fn shr(a: i16,  n: u32)  -> i16  = Floor::sshr<i16, u32>(a, n) }
impl Shr<i16,  u64,  i16> { fn shr(a: i16,  n: u64)  -> i16  = Floor::sshr<i16, u64>(a, n) }
impl Shr<i16,  bit,  i16> { fn shr(a: i16,  n: bit)  -> i16  = Floor::sshr<i16, bit>(a, n) }

impl Shr<i32,  i8,   i32> { fn shr(a: i32,  n: i8)   -> i32  = Floor::sshr<i32, i8>(a, n) }
impl Shr<i32,  i16,  i32> { fn shr(a: i32,  n: i16)  -> i32  = Floor::sshr<i32, i16>(a, n) }
impl Shr<i32,  i32,  i32> { fn shr(a: i32,  n: i32)  -> i32  = Floor::sshr<i32, i32>(a, n) }
impl Shr<i32,  i64,  i32> { fn shr(a: i32,  n: i64)  -> i32  = Floor::sshr<i32, i64>(a, n) }
impl Shr<i32,  u8,   i32> { fn shr(a: i32,  n: u8)   -> i32  = Floor::sshr<i32, u8>(a, n) }
impl Shr<i32,  byte, i32> { fn shr(a: i32,  n: byte) -> i32  = Floor::sshr<i32, byte>(a, n) }
impl Shr<i32,  u16,  i32> { fn shr(a: i32,  n: u16)  -> i32  = Floor::sshr<i32, u16>(a, n) }
impl Shr<i32,  u32,  i32> { fn shr(a: i32,  n: u32)  -> i32  = Floor::sshr<i32, u32>(a, n) }
impl Shr<i32,  u64,  i32> { fn shr(a: i32,  n: u64)  -> i32  = Floor::sshr<i32, u64>(a, n) }
impl Shr<i32,  bit,  i32> { fn shr(a: i32,  n: bit)  -> i32  = Floor::sshr<i32, bit>(a, n) }

impl Shr<i64,  i8,   i64> { fn shr(a: i64,  n: i8)   -> i64  = Floor::sshr<i64, i8>(a, n) }
impl Shr<i64,  i16,  i64> { fn shr(a: i64,  n: i16)  -> i64  = Floor::sshr<i64, i16>(a, n) }
impl Shr<i64,  i32,  i64> { fn shr(a: i64,  n: i32)  -> i64  = Floor::sshr<i64, i32>(a, n) }
impl Shr<i64,  i64,  i64> { fn shr(a: i64,  n: i64)  -> i64  = Floor::sshr<i64, i64>(a, n) }
impl Shr<i64,  u8,   i64> { fn shr(a: i64,  n: u8)   -> i64  = Floor::sshr<i64, u8>(a, n) }
impl Shr<i64,  byte, i64> { fn shr(a: i64,  n: byte) -> i64  = Floor::sshr<i64, byte>(a, n) }
impl Shr<i64,  u16,  i64> { fn shr(a: i64,  n: u16)  -> i64  = Floor::sshr<i64, u16>(a, n) }
impl Shr<i64,  u32,  i64> { fn shr(a: i64,  n: u32)  -> i64  = Floor::sshr<i64, u32>(a, n) }
impl Shr<i64,  u64,  i64> { fn shr(a: i64,  n: u64)  -> i64  = Floor::sshr<i64, u64>(a, n) }
impl Shr<i64,  bit,  i64> { fn shr(a: i64,  n: bit)  -> i64  = Floor::sshr<i64, bit>(a, n) }

impl Shr<u8,   i8,   u8>  { fn shr(a: u8,   n: i8)   -> u8   = Floor::ushr<u8, i8>(a, n) }
impl Shr<u8,   i16,  u8>  { fn shr(a: u8,   n: i16)  -> u8   = Floor::ushr<u8, i16>(a, n) }
impl Shr<u8,   i32,  u8>  { fn shr(a: u8,   n: i32)  -> u8   = Floor::ushr<u8, i32>(a, n) }
impl Shr<u8,   i64,  u8>  { fn shr(a: u8,   n: i64)  -> u8   = Floor::ushr<u8, i64>(a, n) }
impl Shr<u8,   u8,   u8>  { fn shr(a: u8,   n: u8)   -> u8   = Floor::ushr<u8, u8>(a, n) }
impl Shr<u8,   byte, u8>  { fn shr(a: u8,   n: byte) -> u8   = Floor::ushr<u8, byte>(a, n) }
impl Shr<u8,   u16,  u8>  { fn shr(a: u8,   n: u16)  -> u8   = Floor::ushr<u8, u16>(a, n) }
impl Shr<u8,   u32,  u8>  { fn shr(a: u8,   n: u32)  -> u8   = Floor::ushr<u8, u32>(a, n) }
impl Shr<u8,   u64,  u8>  { fn shr(a: u8,   n: u64)  -> u8   = Floor::ushr<u8, u64>(a, n) }
impl Shr<u8,   bit,  u8>  { fn shr(a: u8,   n: bit)  -> u8   = Floor::ushr<u8, bit>(a, n) }

impl Shr<byte, i8,   byte> { fn shr(a: byte, n: i8)   -> byte = Floor::ushr<byte, i8>(a, n) }
impl Shr<byte, i16,  byte> { fn shr(a: byte, n: i16)  -> byte = Floor::ushr<byte, i16>(a, n) }
impl Shr<byte, i32,  byte> { fn shr(a: byte, n: i32)  -> byte = Floor::ushr<byte, i32>(a, n) }
impl Shr<byte, i64,  byte> { fn shr(a: byte, n: i64)  -> byte = Floor::ushr<byte, i64>(a, n) }
impl Shr<byte, u8,   byte> { fn shr(a: byte, n: u8)   -> byte = Floor::ushr<byte, u8>(a, n) }
impl Shr<byte, byte, byte> { fn shr(a: byte, n: byte) -> byte = Floor::ushr<byte, byte>(a, n) }
impl Shr<byte, u16,  byte> { fn shr(a: byte, n: u16)  -> byte = Floor::ushr<byte, u16>(a, n) }
impl Shr<byte, u32,  byte> { fn shr(a: byte, n: u32)  -> byte = Floor::ushr<byte, u32>(a, n) }
impl Shr<byte, u64,  byte> { fn shr(a: byte, n: u64)  -> byte = Floor::ushr<byte, u64>(a, n) }
impl Shr<byte, bit,  byte> { fn shr(a: byte, n: bit)  -> byte = Floor::ushr<byte, bit>(a, n) }

impl Shr<u16,  i8,   u16> { fn shr(a: u16,  n: i8)   -> u16  = Floor::ushr<u16, i8>(a, n) }
impl Shr<u16,  i16,  u16> { fn shr(a: u16,  n: i16)  -> u16  = Floor::ushr<u16, i16>(a, n) }
impl Shr<u16,  i32,  u16> { fn shr(a: u16,  n: i32)  -> u16  = Floor::ushr<u16, i32>(a, n) }
impl Shr<u16,  i64,  u16> { fn shr(a: u16,  n: i64)  -> u16  = Floor::ushr<u16, i64>(a, n) }
impl Shr<u16,  u8,   u16> { fn shr(a: u16,  n: u8)   -> u16  = Floor::ushr<u16, u8>(a, n) }
impl Shr<u16,  byte, u16> { fn shr(a: u16,  n: byte) -> u16  = Floor::ushr<u16, byte>(a, n) }
impl Shr<u16,  u16,  u16> { fn shr(a: u16,  n: u16)  -> u16  = Floor::ushr<u16, u16>(a, n) }
impl Shr<u16,  u32,  u16> { fn shr(a: u16,  n: u32)  -> u16  = Floor::ushr<u16, u32>(a, n) }
impl Shr<u16,  u64,  u16> { fn shr(a: u16,  n: u64)  -> u16  = Floor::ushr<u16, u64>(a, n) }
impl Shr<u16,  bit,  u16> { fn shr(a: u16,  n: bit)  -> u16  = Floor::ushr<u16, bit>(a, n) }

impl Shr<u32,  i8,   u32> { fn shr(a: u32,  n: i8)   -> u32  = Floor::ushr<u32, i8>(a, n) }
impl Shr<u32,  i16,  u32> { fn shr(a: u32,  n: i16)  -> u32  = Floor::ushr<u32, i16>(a, n) }
impl Shr<u32,  i32,  u32> { fn shr(a: u32,  n: i32)  -> u32  = Floor::ushr<u32, i32>(a, n) }
impl Shr<u32,  i64,  u32> { fn shr(a: u32,  n: i64)  -> u32  = Floor::ushr<u32, i64>(a, n) }
impl Shr<u32,  u8,   u32> { fn shr(a: u32,  n: u8)   -> u32  = Floor::ushr<u32, u8>(a, n) }
impl Shr<u32,  byte, u32> { fn shr(a: u32,  n: byte) -> u32  = Floor::ushr<u32, byte>(a, n) }
impl Shr<u32,  u16,  u32> { fn shr(a: u32,  n: u16)  -> u32  = Floor::ushr<u32, u16>(a, n) }
impl Shr<u32,  u32,  u32> { fn shr(a: u32,  n: u32)  -> u32  = Floor::ushr<u32, u32>(a, n) }
impl Shr<u32,  u64,  u32> { fn shr(a: u32,  n: u64)  -> u32  = Floor::ushr<u32, u64>(a, n) }
impl Shr<u32,  bit,  u32> { fn shr(a: u32,  n: bit)  -> u32  = Floor::ushr<u32, bit>(a, n) }

impl Shr<u64,  i8,   u64> { fn shr(a: u64,  n: i8)   -> u64  = Floor::ushr<u64, i8>(a, n) }
impl Shr<u64,  i16,  u64> { fn shr(a: u64,  n: i16)  -> u64  = Floor::ushr<u64, i16>(a, n) }
impl Shr<u64,  i32,  u64> { fn shr(a: u64,  n: i32)  -> u64  = Floor::ushr<u64, i32>(a, n) }
impl Shr<u64,  i64,  u64> { fn shr(a: u64,  n: i64)  -> u64  = Floor::ushr<u64, i64>(a, n) }
impl Shr<u64,  u8,   u64> { fn shr(a: u64,  n: u8)   -> u64  = Floor::ushr<u64, u8>(a, n) }
impl Shr<u64,  byte, u64> { fn shr(a: u64,  n: byte) -> u64  = Floor::ushr<u64, byte>(a, n) }
impl Shr<u64,  u16,  u64> { fn shr(a: u64,  n: u16)  -> u64  = Floor::ushr<u64, u16>(a, n) }
impl Shr<u64,  u32,  u64> { fn shr(a: u64,  n: u32)  -> u64  = Floor::ushr<u64, u32>(a, n) }
impl Shr<u64,  u64,  u64> { fn shr(a: u64,  n: u64)  -> u64  = Floor::ushr<u64, u64>(a, n) }
impl Shr<u64,  bit,  u64> { fn shr(a: u64,  n: bit)  -> u64  = Floor::ushr<u64, bit>(a, n) }

impl Shr<bit,  i8,   bit> { fn shr(a: bit,  n: i8)   -> bit  = Floor::ushr<bit, i8>(a, n) }
impl Shr<bit,  i16,  bit> { fn shr(a: bit,  n: i16)  -> bit  = Floor::ushr<bit, i16>(a, n) }
impl Shr<bit,  i32,  bit> { fn shr(a: bit,  n: i32)  -> bit  = Floor::ushr<bit, i32>(a, n) }
impl Shr<bit,  i64,  bit> { fn shr(a: bit,  n: i64)  -> bit  = Floor::ushr<bit, i64>(a, n) }
impl Shr<bit,  u8,   bit> { fn shr(a: bit,  n: u8)   -> bit  = Floor::ushr<bit, u8>(a, n) }
impl Shr<bit,  byte, bit> { fn shr(a: bit,  n: byte) -> bit  = Floor::ushr<bit, byte>(a, n) }
impl Shr<bit,  u16,  bit> { fn shr(a: bit,  n: u16)  -> bit  = Floor::ushr<bit, u16>(a, n) }
impl Shr<bit,  u32,  bit> { fn shr(a: bit,  n: u32)  -> bit  = Floor::ushr<bit, u32>(a, n) }
impl Shr<bit,  u64,  bit> { fn shr(a: bit,  n: u64)  -> bit  = Floor::ushr<bit, u64>(a, n) }
impl Shr<bit,  bit,  bit> { fn shr(a: bit,  n: bit)  -> bit  = Floor::ushr<bit, bit>(a, n) }

// ═══════════════════════════════════════════════════════════════════════════
//  Logical NOT — `!` over Bool. Total and eager (one instruction), so it is an
//  ordinary unary trait, not the branch-tier carve-out `&&`/`||` are. `!a` is
//  `a == false`, so Bool's impl is `ieq` against `false`. `!` is a value
//  operator; `not` is a type operator, which negates a test after `is` and
//  never a value (owner, two-operator-sets). `not` is contextual in name
//  position, so `fn not` is a plain method name here.
// ═══════════════════════════════════════════════════════════════════════════

trait Not<T> {
   fn not(a: T) -> T
}

impl Not<Bool> { fn not(a: Bool) -> Bool = Floor::ieq<Bool>(a, false) }

// ═══════════════════════════════════════════════════════════════════════════
//  Concatenation and append. `a ++ b` makes a new list of both sizes and
//  changes neither; `xs.append(ys)` writes the filled items of ys into the free
//  slots of xs, which keeps its size. A string is a list of bytes, so both work
//  on strings too.
// ═══════════════════════════════════════════════════════════════════════════

// `++` is Concat, NOT `Add`. From `List<T, n>` and `List<T, m>` it makes a
// `List<T, n + m>`, as `String<2> ++ String<3>` is `String<5>`: slot i of the
// result is slot i of `a`, filled or empty, and slot n + j is slot j of `b`. It
// moves no item and never overflows.
trait Concat<A, B, R> {
   fn concat(a: A, b: B) -> R
}

impl<T, n: Size, m: Size> Concat<List<T, n>, List<T, m>, List<T, n + m>> {
   fn concat(a: List<T, n>, b: List<T, m>) -> List<T, n + m> = Floor::concatenated<T, n, m>(a, b)
}

// `xs.append(ys)` writes the filled items of ys, in slot order, into the free
// slots of xs, the first empty one first. xs keeps its type and is written where
// it lies, so it is a mut parameter, and the caller passes a place it may write,
// as in `match xs.append(ys) { | Unit => … | CollectionFull => … }`. When the
// items do not all fit, it writes nothing and answers `CollectionFull`.
trait Append<A, B> {
   fn append(mut a: A, b: B) -> Unit or CollectionFull
}

impl<T, n: Size, m: Size> Append<List<T, n>, List<T, m>> {
   fn append(mut c: List<T, n>, items: List<T, m>) -> Unit or CollectionFull = Floor::appended<T, n, m>(c, items)
}

// ═══════════════════════════════════════════════════════════════════════════
//  Errors. Each error type of the stdlib is an error through its impl of
//  `Error`, Types.ck's, whose hint says what went wrong.
// ═══════════════════════════════════════════════════════════════════════════

impl Error<IntegerBound> {
   fn hint(e: IntegerBound) -> String =
      match e {
      | Overflow => "the answer lies past its integer type"
      | ShiftPastWidth => "the shift's amount lies outside the width of its type"
      | DivideByZero => "the divisor is 0"
      }
}

impl Error<CollectionFull> {
   fn hint(e: CollectionFull) -> String = "the items to append outnumber the list's free slots"
}

// ═══════════════════════════════════════════════════════════════════════════
//  Show, and the impls of the traits above at every list, and Show at Int.
// ═══════════════════════════════════════════════════════════════════════════

// `Show::show(x) -> String` — values → strings, per-type CkLang impl, never a
// compiler formatter and never auto-derived: a string's below, and an Int's, its decimal digits in CkLang.
trait Show<T> {
   fn show(x: T) -> String
}

// Two lists of one type are equal when the same slots are filled and each filled slot holds equal values, compared by
// the element's own `Equals`; what lies in a cleared slot counts for nothing. The first loop holds every filled slot of
// `a` to the same slot of `b`, the second every filled slot of `b` to a filled slot of `a`. The impl covers a list only
// where its element has `Equals`; an `==` on any other list is refused.
impl<T, n: Size> Equals<List<T, n>> where T is Equals {
   fn equals(a: List<T, n>, b: List<T, n>) -> Bool {
      let mut r: Bool = true;
      for (x, i) in a {
         match b[i] {
            | Some(y) => if !x.equals(y) { mut r with false; }
            | None => mut r with false
         }
      }
      for (_, i) in b {
         match a[i] {
            | Some(_) => {}
            | None => mut r with false
         }
      }
      r
   }
   fn not_equals(a: List<T, n>, b: List<T, n>) -> Bool = !a.equals(b)
}

// A string shows as itself: its filled bytes in slot order, the holes skipped as a `for` skips them. A `String` holds
// 64 bytes, so a longer list shows its first 64 filled bytes, and each byte past them finds `shown` full.
impl<n: Size> Show<List<byte, n>> {
   fn show(x: List<byte, n>) -> String {
      let mut shown: String = [];
      for b in x {
         match shown.append([b]) {
         | Unit => {}
         | CollectionFull => {}
         }
      }
      shown
   }
}

// An Int shows as its decimal digits, the most significant first, after a `-` when it is negative: `0`, `-42`,
// `9223372036854775807`. That is at most a sign and `int_digits`, 19, digits, 20 of the 64 bytes a String holds. The digits are taken
// from the least significant up off `rest`, which starts as the Int when it is not positive and as its negation when
// it is, since every positive Int has a negation and the minimum has none. Each remainder of `rest` by 10 lies in -9
// to 0, so its digit's byte is `zero_digit` less it, and the division moves `rest` on to the next digit, until none
// is left. The digits wait in `digits` from the least significant up, and the loop over its slots from the last writes
// them out from the most significant, the empty slots past them skipped.
impl Show<Int> {
   fn show(x: Int) -> String {
      let mut rest: Int = x;
      if x > 0 {
         mut rest with -x;
      }
      let mut digits: List<byte, int_digits> = [];
      let mut more: Bool = true;
      while<int_digits> more {
         let digit: byte = (zero_digit - rest rem 10)::<byte>;
         match digits.append([digit]) {
         | Unit => {}
         | CollectionFull => {}
         }
         mut rest with rest / 10;
         mut more with rest != 0;
      }
      let mut shown: String = [];
      if x < 0 {
         match shown.append([minus_sign]) {
         | Unit => {}
         | CollectionFull => {}
         }
      }
      let last: Int = int_digits - 1;
      for i in int_digits {
         match digits[last - i] {
         | Some(digit) => {
            match shown.append([digit]) {
            | Unit => {}
            | CollectionFull => {}
            }
         }
         | None => {}
         }
      }
      shown
   }
}

// The most decimal digits an Int has, the 19 of its largest, 9223372036854775807; the byte of the digit 0, after which
// the digits 1 to 9 follow; and the byte of a minus sign, in ASCII.
const int_digits: Int = 19;
const zero_digit: Int = 48;
const minus_sign: byte = 45;

// Every list is a Collection, a string too, since a string is a list of bytes: its slots, its first empty slot and the
// emptying of every slot or one slot where it lies are Floor leaves, which the compiler delivers. A call of one of these
// methods on a list is the leaf in place, so it costs what the leaf costs and no call.
impl<E, n: Size> Collection<List<E, n>> {
   size: n
   fn len(c: List<E, n>) -> Int = Floor::slots<E, n>(c)
   fn pos(c: List<E, n>) -> Int = Floor::first_empty<E, n>(c)
   fn clear(mut c: List<E, n>) -> Unit = Floor::cleared<E, n>(c)
   fn clear(mut c: List<E, n>, slot: Int) -> Unit = Floor::cleared_at<E, n>(c, slot)
}

// `c.cut<n>()` keeps the first n slots of a collection, each where it was, filled or empty as it was; the slots from n
// on are what it loses, so a cut is a named step and never a `::<T>`. A cut to more slots than the collection has loses
// nothing, and the slots past its own are empty, as a widening leaves them. Its answer is the collection's own type
// with its `size` set to n, as `String<5>` cut to 3 is a `String<3>`.
trait Cut<C> where C is Collection {
   fn cut<n: Size>(c: C) -> C<size: n>
}

// A list keeps each filled slot below n where it was; every other slot of the answer is empty.
impl<E, m: Size> Cut<List<E, m>> {
   fn cut<n: Size>(c: List<E, m>) -> List<E, n> {
      let mut kept: List<E, n> = [];
      mut kept {
         for (x, i) in c {
            if i < kept.len() {
               kept[i] = x;
            }
         }
      }
      kept
   }
}

// ═══════════════════════════════════════════════════════════════════════════
//  Widen — how a type keeps its value in another instance of itself that differs
//  in a number no part of it holds, whose encoding the type alone knows. An impl
//  names the part that widens in its head, the one it leaves open, as `places` of
//  `impl<p: Size> Widen<Decimal<places: p>>`, and `widen` answers T with that part
//  set to q, of that part's kind, and every other part as it is. `x::<T>` of such
//  a value calls the `widen` of its type's impl at the q of the type it converts
//  into. A type with no impl does not convert so.
// ═══════════════════════════════════════════════════════════════════════════

trait Widen<T> {
   fn widen<q>(x: T) -> T
}

// ═══════════════════════════════════════════════════════════════════════════
//  Literal — a newtype claims its literals. A claim names the marker written
//  after a literal's digits, `impl Literal<Percent, suffix: "%">`, and `12%`
//  is then a Percent wherever it stands; a marker has one owner, the first
//  claim on it. A claim with no marker, `impl Literal<Percent>`, is the door
//  of a literal written where a Percent is expected. Its `from` takes the
//  literal's body, an integer, and answers the newtype or the errors a
//  literal may meet, as `fn from(n: Int) -> Percent or TooLarge`. Every
//  literal goes through `from` while compiling: the newtype stands where it
//  stood, and an error refuses it. A value that is no literal goes through a
//  call of `from` the program writes.
// ═══════════════════════════════════════════════════════════════════════════

trait Literal<T, suffix: String = ""> {
   fn from<E>(body: Int) -> T or E
}

// ═══════════════════════════════════════════════════════════════════════════
//  Decimal — CkLang's exact fractional number, `Decimal<p>` of Types.ck, over
//  the i64 inside: each body reads its decimals as their i64 units, which changes
//  no byte, and an answer of units as the Decimal it is. `+` and `-` keep the
//  places, `*` by an Int keeps them, `*` by a Decimal adds them, the exact
//  product, `/` by an Int keeps them and drops what lies past the last place, as
//  an Int's `/` drops its fraction, and a Decimal equals and orders against a
//  Decimal of its places alone. A newtype has every impl of its representation
//  it declares no impl of the trait for, read at it, so a Decimal negates and
//  takes its remainder as the i64 of its units does; its own `/` keeps out the
//  i64's, whose quotient of units would count no units, and its own `<<` and
//  `>>`, by an Int's count of bits, keep out the i64's, which would read a
//  Decimal's units as the count. An answer past the i64 raises `Overflow`, as
//  the integers' does.
// ═══════════════════════════════════════════════════════════════════════════

impl<p: Size> Add<Decimal<p>, Decimal<p>, Decimal<p>> { fn add(a: Decimal<p>, b: Decimal<p>) -> Decimal<p> = Floor::iadd<i64>(a::<i64>, b::<i64>)::<Decimal<p>> }
impl<p: Size> Sub<Decimal<p>, Decimal<p>, Decimal<p>> { fn sub(a: Decimal<p>, b: Decimal<p>) -> Decimal<p> = Floor::isub<i64>(a::<i64>, b::<i64>)::<Decimal<p>> }
impl<p: Size> Mul<Decimal<p>, i64, Decimal<p>> { fn mul(a: Decimal<p>, n: i64) -> Decimal<p> = Floor::imul<i64>(a::<i64>, n)::<Decimal<p>> }
impl<a: Size, b: Size> Mul<Decimal<a>, Decimal<b>, Decimal<a + b>> { fn mul(x: Decimal<a>, y: Decimal<b>) -> Decimal<a + b> = Floor::imul<i64>(x::<i64>, y::<i64>)::<Decimal<a + b>> }
impl<p: Size> Div<Decimal<p>, i64, Decimal<p>> { fn div(a: Decimal<p>, n: i64) -> Decimal<p> = Floor::sdiv<i64>(a::<i64>, n)::<Decimal<p>> }
impl<p: Size> Shl<Decimal<p>, i64, Decimal<p>> { fn shl(a: Decimal<p>, n: i64) -> Decimal<p> = Floor::ishl<i64, i64>(a::<i64>, n)::<Decimal<p>> }
impl<p: Size> Shr<Decimal<p>, i64, Decimal<p>> { fn shr(a: Decimal<p>, n: i64) -> Decimal<p> = Floor::sshr<i64, i64>(a::<i64>, n)::<Decimal<p>> }

// Widen: `x::<Decimal<3>>` of a `Decimal<1>` calls `widen<3>` of this impl, and the
// value stays the same: its units count 10^-q now, each 10^-p unit 10^(q - p) of them,
// so 1.5 is 15 tenths and 1500 thousandths. Its `where` keeps out, where the
// conversion is written, fewer places, which would lose a digit, and more than 18
// gained, which would multiply every unit but 0 past what an i64 holds. Units past
// the i64 raise `Overflow` as the multiplication runs.
impl<p: Size> Widen<Decimal<places: p>> {
   fn widen<q: Size>(x: Decimal<places: p>) where q >= p and q - p <= 18 -> Decimal<places: q> {
      let mut units: i64 = x::<i64>;
      let mut places: Size = p;
      while<18> places < q {
         mut units with Floor::imul<i64>(units, 10);
         mut places with places + 1;
      }
      units::<Decimal<places: q>>
   }
}

impl<p: Size> Equals<Decimal<p>> {
   fn equals(a: Decimal<p>, b: Decimal<p>)     -> Bool = Floor::ieq<i64>(a::<i64>, b::<i64>)
   fn not_equals(a: Decimal<p>, b: Decimal<p>) -> Bool = Floor::ine<i64>(a::<i64>, b::<i64>)
}

impl<p: Size> Ord<Decimal<p>> {
   fn lt(a: Decimal<p>, b: Decimal<p>) -> Bool = Floor::slt<i64>(a::<i64>, b::<i64>)
   fn le(a: Decimal<p>, b: Decimal<p>) -> Bool = Floor::sle<i64>(a::<i64>, b::<i64>)
   fn gt(a: Decimal<p>, b: Decimal<p>) -> Bool = Floor::sgt<i64>(a::<i64>, b::<i64>)
   fn ge(a: Decimal<p>, b: Decimal<p>) -> Bool = Floor::sge<i64>(a::<i64>, b::<i64>)
}
