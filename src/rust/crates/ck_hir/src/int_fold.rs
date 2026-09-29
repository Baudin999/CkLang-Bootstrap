//! The **exact integer fold** — the one integer arithmetic every compile-time
//! evaluator in the compiler runs, and the answer the running binary must
//! agree with (Law 4, "nothing truncates").
//!
//! Four places compute integer arithmetic before the program runs: the module
//! `const` fold and the type-level value expression (`ck_resolve`), the
//! checker's known-value walk and the size-arithmetic engine (`ck_types`),
//! and the bounded evaluator that runs a literal's `from_literal` body. Each
//! of them does its integer arithmetic here and nowhere else ([`fold_int`], or
//! [`exact_int`] to name an answer that does not fit), so an operation has one
//! answer or one refusal wherever the compiler asks.
//!
//! An operation runs AT a scalar leaf's [`LeafRepr`]: its operands are values
//! of that type and its answer must be one. The answer is computed exactly,
//! in `i128`, and handed back only when it fits; otherwise the fold refuses:
//!
//! - `+ - *` and division refuse an answer outside the type
//!   ([`IntRefusal::Overflow`]): `i64::MAX + 1`, `0 - 1` at `u8`,
//!   `i64::MIN / -1`. A negation is `0 - a`, so `-i64::MIN` and `-1` at `u8`
//!   refuse by the same rule.
//! - A shift is a **bit** operation, not a multiplication (ruling R20, which
//!   V5 derived from `Floor.ck`): `ishl` takes the full integer set sign-blind, beside
//!   `band`/`bor`, where a multiply-by-2^n would need the signed/unsigned split
//!   the floor gives `sdiv`/`udiv`. Its answer is the operand's bit pattern
//!   moved `n` places, the bits past the top gone by definition, as the right
//!   shifts drop the bits past the bottom. What refuses is an AMOUNT that names
//!   no shift of a `size`-bit pattern ([`IntRefusal::ShiftPastWidth`]): the
//!   machine masks `n` to its low bits, so `1 << 64` would answer `1`.
//! - Division and remainder by zero refuse ([`IntRefusal::DivideByZero`]).
//! - A conversion (`x::u8`, `Floor::ireduce`) carries a VALUE into another
//!   type, and refuses a value that type does not hold ([`convert`]): 300 is
//!   no byte, and -1 is no `u64`.
//!
//! [`IntOp::refusals`] says which of these an operation can meet; the
//! run-time guard tests exactly those.
//!
//! **Held words.** Every evaluator carries a scalar as one `i64` word. A signed
//! value is held as itself and an unsigned one as its bit pattern, so a `u64`
//! past `2^63` is a negative `i64` ([`LeafRepr::read`] reads it back). Below
//! `2^63` the two agree, which is why a reader that carries plain numbers (a
//! `const`, a known value) can call the same fold.

use crate::LeafRepr;

/// A two-operand integer operation the exact fold computes. Signedness is not
/// part of the operation: it is the [`LeafRepr`] the operation runs at, the
/// way `Floor.ck`'s where-clauses pair `sdiv` with the signed leaves.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum IntOp {
    /// `a + b`.
    Add,
    /// `a - b`; a negation is `0 - a`.
    Sub,
    /// `a * b`.
    Mul,
    /// `a * b` modulo `2^size`, the residue read back at the repr: always an
    /// answer (ruling R23). Named apart from [`Self::Mul`] because it is a
    /// different operation: FNV-1a multiplies in the ring of 64-bit words, and
    /// `*` means the integer product.
    MulMod,
    /// `a / b`, truncated toward zero.
    Div,
    /// `a % b`, with the sign of `a`.
    Rem,
    /// `a` shifted `b` bits toward the top.
    Shl,
    /// `a` shifted `b` bits toward the bottom: arithmetic at a signed repr,
    /// logical at an unsigned one.
    Shr,
}

impl IntOp {
    /// The refusals this operation can meet at a repr of signedness `signed`,
    /// in the order the run-time guard tests them. The ONE answer to "which
    /// operations can refuse": the fold meets exactly these, the lowering
    /// guards exactly these, and a leaf with none is not guarded.
    #[must_use]
    pub const fn refusals(self, signed: bool) -> &'static [IntRefusal] {
        match self {
            Self::Add | Self::Sub | Self::Mul => &[IntRefusal::Overflow],
            // `MIN / -1` is 2^63 at `i64`; an unsigned quotient always fits.
            Self::Div if signed => &[IntRefusal::DivideByZero, IntRefusal::Overflow],
            // `MIN % -1` is 0, a remainder always fits.
            Self::Div | Self::Rem => &[IntRefusal::DivideByZero],
            Self::Shl | Self::Shr => &[IntRefusal::ShiftPastWidth],
            Self::MulMod => &[],
        }
    }

    /// The operation a floor opcode performs, and how many operands it reads.
    /// `None` for every opcode whose answer cannot leave its type (a
    /// comparison, a bitwise op, a conversion) or that is not integer
    /// arithmetic at all.
    #[must_use]
    pub fn of_opcode(opcode: &str) -> Option<(Self, Arity)> {
        Some(match opcode {
            "iadd" => (Self::Add, Arity::Binary),
            "isub" => (Self::Sub, Arity::Binary),
            "ineg" => (Self::Sub, Arity::Negation),
            "imul" => (Self::Mul, Arity::Binary),
            "imul_mod" => (Self::MulMod, Arity::Binary),
            "sdiv" | "udiv" => (Self::Div, Arity::Binary),
            "srem" | "urem" => (Self::Rem, Arity::Binary),
            "ishl" => (Self::Shl, Arity::Binary),
            "sshr" | "ushr" => (Self::Shr, Arity::Binary),
            _ => return None,
        })
    }

    /// The operation an operator's trait method performs (`+` is `add`, a
    /// prefix `-` is `neg`), for the evaluators that fold operator source
    /// rather than a floor leaf. `None` for a method outside the integer set.
    #[must_use]
    pub fn of_method(method: &str) -> Option<(Self, Arity)> {
        Some(match method {
            "add" => (Self::Add, Arity::Binary),
            "sub" => (Self::Sub, Arity::Binary),
            "neg" => (Self::Sub, Arity::Negation),
            "mul" => (Self::Mul, Arity::Binary),
            "div" => (Self::Div, Arity::Binary),
            "rem" => (Self::Rem, Arity::Binary),
            "shl" => (Self::Shl, Arity::Binary),
            "shr" => (Self::Shr, Arity::Binary),
            _ => return None,
        })
    }
}

/// How many operands an [`IntOp`] application reads.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Arity {
    /// Two operands, `a op b`.
    Binary,
    /// One operand `a`, folded as `0 - a`.
    Negation,
}

/// Why an integer operation has no answer at its type.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum IntRefusal {
    /// The exact answer is not a value of the type.
    Overflow,
    /// A shift amount outside `0..size`.
    ShiftPastWidth,
    /// A division or remainder by zero.
    DivideByZero,
}

impl LeafRepr {
    /// The inclusive range of integers this repr holds, or `None` for a float
    /// repr, which holds no integer by this law: `-2^(size-1) ..= 2^(size-1) - 1`
    /// signed, `0 ..= 2^size - 1` unsigned, so `u64` holds every value up to
    /// `2^64 - 1`. The ONE fit law of Law 4 (owner ruling 2026-09-29): the
    /// `const` admission, the checker's known-value refusal (E0764) and the
    /// exact fold all ask it.
    #[must_use]
    pub fn int_range(self) -> Option<(i128, i128)> {
        if self.float {
            return None;
        }
        let width = self.bit_width();
        Some(if self.signed {
            let half = 1i128 << (width - 1);
            (-half, half - 1)
        } else {
            (0, (1i128 << width) - 1)
        })
    }

    /// Whether `value` is a value of this repr ([`Self::int_range`]).
    #[must_use]
    pub fn holds_int(self, value: i128) -> bool {
        self.int_range()
            .is_some_and(|(lo, hi)| (lo..=hi).contains(&value))
    }

    /// The value the held word `held` names at this repr: its low `size` bits,
    /// sign-extended when signed. That is the machine's own view of an operand
    /// in a `size`-bit register, so a byte loaded zero-extended as 255 is -1 at
    /// `i8`, and a `u64` held as a negative word is its value past `2^63`.
    #[must_use]
    pub fn read(self, held: i64) -> i128 {
        let spare = 64 - self.bit_width();
        let low = (held.cast_unsigned() << spare) >> spare;
        if self.signed {
            i128::from((low.cast_signed() << spare) >> spare)
        } else {
            i128::from(low)
        }
    }

    /// The held word for `value`, or [`IntRefusal::Overflow`] when `value` is
    /// not a value of this repr.
    ///
    /// # Errors
    /// [`IntRefusal::Overflow`] for a value outside [`Self::int_range`].
    pub fn hold(self, value: i128) -> Result<i64, IntRefusal> {
        if !self.holds_int(value) {
            return Err(IntRefusal::Overflow);
        }
        // A signed value fits `i64`; an unsigned one fits `u64` and is held as
        // its bit pattern, so a `u64` past `2^63` is a negative word.
        i64::try_from(value)
            .or_else(|_| u64::try_from(value).map(u64::cast_signed))
            .map_err(|_| IntRefusal::Overflow)
    }

    /// The repr's bit width as a shift count, `1..=64`.
    fn bit_width(self) -> u32 {
        u32::try_from(self.size).map_or(64, |size| size.clamp(1, 64))
    }
}

/// `a op b` at `repr`, as an exact number, before it is asked to fit: the sum
/// `i64::MAX + 1` is `2^63` here, and [`IntRefusal::Overflow`] only in
/// [`fold_int`]. `a` and `b` are held words ([`LeafRepr::read`]). The
/// known-value refusal reads this to NAME the answer that does not fit (E0764).
///
/// # Errors
/// [`IntRefusal::ShiftPastWidth`] and [`IntRefusal::DivideByZero`], which have
/// no number at all, and [`IntRefusal::Overflow`] for a `u64 * u64` product past
/// `i128`, which no repr holds.
pub fn exact_int(op: IntOp, repr: LeafRepr, a: i64, b: i64) -> Result<i128, IntRefusal> {
    debug_assert!(!repr.float && (1..=64).contains(&repr.size));
    let (x, y) = (repr.read(a), repr.read(b));
    if y == 0 && matches!(op, IntOp::Div | IntOp::Rem) {
        return Err(IntRefusal::DivideByZero);
    }
    Ok(match op {
        // Two values below `2^64` in magnitude: sum and difference fit `i128`.
        IntOp::Add => x + y,
        IntOp::Sub => x - y,
        IntOp::Mul => x.checked_mul(y).ok_or(IntRefusal::Overflow)?,
        // The low `size` bits of the product are the residue; the word product
        // keeps all 64 of them.
        IntOp::MulMod => repr.read(a.wrapping_mul(b)),
        IntOp::Div => x / y,
        IntOp::Rem => x % y,
        IntOp::Shl | IntOp::Shr => shift(op, repr, a, y)?,
    })
}

/// `a op b` at `repr`: the held answer, or why there is none. `a` and `b` are
/// held words ([`LeafRepr::read`]).
///
/// # Errors
/// The [`IntRefusal`] when the operation has no answer at `repr`.
pub fn fold_int(op: IntOp, repr: LeafRepr, a: i64, b: i64) -> Result<i64, IntRefusal> {
    repr.hold(exact_int(op, repr, a, b)?)
}

/// Whether a floor opcode is a width conversion (`ireduce`, `sextend`,
/// `uextend`): a value carried from one integer type into another, folded by
/// [`convert`].
#[must_use]
pub fn is_conversion(opcode: &str) -> bool {
    matches!(opcode, "ireduce" | "sextend" | "uextend")
}

/// The held word `held` of type `from`, carried into type `to`: the same
/// value, or [`IntRefusal::Overflow`] when `to` does not hold it. `300` at
/// `i64` into `u8` refuses; `-1` at `i8` into `u64` refuses; `255` at `u8`
/// into `i64` is `255`.
///
/// # Errors
/// [`IntRefusal::Overflow`] for a value outside `to`'s range.
pub fn convert(from: LeafRepr, to: LeafRepr, held: i64) -> Result<i64, IntRefusal> {
    to.hold(from.read(held))
}

/// `-a` at `repr`: `0 - a`, so it refuses exactly where the subtraction does.
///
/// # Errors
/// [`IntRefusal::Overflow`] for `-MIN` at a signed repr and for any nonzero
/// operand at an unsigned one.
pub fn fold_neg(repr: LeafRepr, a: i64) -> Result<i64, IntRefusal> {
    fold_int(IntOp::Sub, repr, 0, a)
}

/// The held word `held`'s `repr.size`-bit pattern shifted by `n`, bits past
/// either end dropped, read back at `repr`: always a value of `repr`.
fn shift(op: IntOp, repr: LeafRepr, held: i64, n: i128) -> Result<i128, IntRefusal> {
    let n = u32::try_from(n)
        .ok()
        .filter(|&n| u64::from(n) < repr.size)
        .ok_or(IntRefusal::ShiftPastWidth)?;
    // Held sign-extended at a signed repr and zero-extended at an unsigned one,
    // so `>>` on the word is the arithmetic shift and the logical one shifts
    // in zeros.
    let word = repr.hold(repr.read(held))?;
    let moved = match op {
        IntOp::Shl => word << n,
        _ if repr.signed => word >> n,
        _ => (word.cast_unsigned() >> n).cast_signed(),
    };
    Ok(repr.read(moved))
}

#[cfg(test)]
mod tests {
    use super::{IntOp, IntRefusal, exact_int, fold_int, fold_neg};
    use crate::LeafRepr;

    const fn int(size: u64, signed: bool) -> LeafRepr {
        LeafRepr {
            size,
            signed,
            float: false,
        }
    }
    const I64: LeafRepr = int(64, true);
    const U64: LeafRepr = int(64, false);
    const I8: LeafRepr = int(8, true);
    const U8: LeafRepr = int(8, false);
    const OVER: Result<i64, IntRefusal> = Err(IntRefusal::Overflow);

    #[test]
    fn an_answer_inside_the_type_folds() {
        assert_eq!(fold_int(IntOp::Sub, I64, 0, 1), Ok(-1));
        assert_eq!(fold_int(IntOp::Add, I64, i64::MAX - 1, 1), Ok(i64::MAX));
        assert_eq!(fold_int(IntOp::Mul, U8, 15, 17), Ok(255));
        assert_eq!(fold_int(IntOp::Div, I64, -7, 2), Ok(-3));
        assert_eq!(fold_int(IntOp::Rem, I64, -7, 2), Ok(-1));
        assert_eq!(fold_int(IntOp::Rem, I64, i64::MIN, -1), Ok(0));
    }

    #[test]
    fn an_answer_past_either_edge_refuses() {
        assert_eq!(fold_int(IntOp::Add, I64, i64::MAX, 1), OVER);
        assert_eq!(fold_int(IntOp::Sub, I64, i64::MIN, 1), OVER);
        assert_eq!(fold_int(IntOp::Mul, I64, 1 << 23, 1 << 40), OVER);
        assert_eq!(fold_int(IntOp::Div, I64, i64::MIN, -1), OVER);
        assert_eq!(fold_int(IntOp::Add, U8, 255, 1), OVER);
        assert_eq!(fold_int(IntOp::Sub, U8, 0, 1), OVER);
        assert_eq!(fold_int(IntOp::Mul, U64, -1, -1), OVER);
        assert_eq!(fold_neg(I64, i64::MIN), OVER);
        assert_eq!(fold_neg(U8, 1), OVER);
        assert_eq!(fold_neg(U8, 0), Ok(0));
    }

    #[test]
    fn a_u64_past_two_to_the_63_is_held_as_its_bit_pattern() {
        assert_eq!(fold_int(IntOp::Add, U64, i64::MIN, 1), Ok(i64::MIN + 1));
        assert_eq!(fold_int(IntOp::Add, U64, -1, 1), OVER);
        assert_eq!(fold_int(IntOp::Div, U64, -2, 2), Ok(i64::MAX));
    }

    #[test]
    fn a_sub_word_operand_reads_its_own_bits() {
        // A byte loaded zero-extended as 255 is -1 at `i8`.
        assert_eq!(fold_int(IntOp::Add, I8, 255, 1), Ok(0));
        assert_eq!(fold_int(IntOp::Add, I8, 127, 1), OVER);
    }

    #[test]
    fn a_shift_moves_the_pattern_and_refuses_only_its_amount() {
        assert_eq!(fold_int(IntOp::Shl, I64, 1, 63), Ok(i64::MIN));
        assert_eq!(fold_int(IntOp::Shl, U8, 255, 1), Ok(254));
        assert_eq!(fold_int(IntOp::Shl, I8, 1, 7), Ok(-128));
        assert_eq!(fold_int(IntOp::Shr, I64, -8, 1), Ok(-4));
        assert_eq!(fold_int(IntOp::Shr, U64, -8, 60), Ok(15));
        let past = Err(IntRefusal::ShiftPastWidth);
        assert_eq!(fold_int(IntOp::Shl, I64, 1, 64), past);
        assert_eq!(fold_int(IntOp::Shl, I64, 1, -1), past);
        assert_eq!(fold_int(IntOp::Shr, U8, 1, 8), past);
    }

    /// The edges of each class, both sides: the last value in, the first out.
    #[test]
    fn a_value_fits_exactly_its_repr_range() {
        assert!(U8.holds_int(0) && U8.holds_int(255));
        assert!(!U8.holds_int(256) && !U8.holds_int(-1));
        assert!(I8.holds_int(-128) && I8.holds_int(127));
        assert!(!I8.holds_int(128) && !I8.holds_int(-129));
        let bit = int(1, false);
        assert!(bit.holds_int(1) && !bit.holds_int(2));
        let top = i128::from(u64::MAX);
        assert!(U64.holds_int(top) && !U64.holds_int(top + 1) && !U64.holds_int(-1));
        assert!(I64.holds_int(i128::from(i64::MIN)));
        // A float repr holds no integer by this law: int into float is a
        // cross-class conversion, never a fit question.
        assert_eq!(LeafRepr::word_float().int_range(), None);
        assert!(!LeafRepr::word_float().holds_int(0));
    }

    #[test]
    fn the_exact_answer_is_named_before_it_is_asked_to_fit() {
        assert_eq!(
            exact_int(IntOp::Add, I64, i64::MAX, 1),
            Ok(i128::from(i64::MAX) + 1)
        );
        assert_eq!(exact_int(IntOp::Sub, U8, 0, 1), Ok(-1));
    }

    #[test]
    fn a_modular_product_is_the_residue_at_the_repr() {
        let fnv_prime = 1_099_511_628_211;
        let basis = 1_469_598_103_934_665_603;
        assert_eq!(
            fold_int(IntOp::MulMod, U64, basis, fnv_prime),
            Ok(basis.wrapping_mul(fnv_prime))
        );
        assert_eq!(fold_int(IntOp::MulMod, U8, 16, 17), Ok(16));
        assert_eq!(fold_int(IntOp::MulMod, I8, 64, 2), Ok(-128));
    }

    #[test]
    fn a_zero_divisor_refuses() {
        let zero = Err(IntRefusal::DivideByZero);
        assert_eq!(fold_int(IntOp::Div, I64, 1, 0), zero);
        assert_eq!(fold_int(IntOp::Rem, U8, 1, 0), zero);
    }
}
