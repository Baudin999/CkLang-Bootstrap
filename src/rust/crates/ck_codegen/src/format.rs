//! The **format-driven floor emitter** (Stage A) — one strategy per Cranelift
//! instruction *format*, selected from the source opcode of a `Floor.*` leaf's
//! `= intrinsic.<opcode>(args)` body.
//!
//! The floor is the closed set of pure 1:1 machine emissions: each `Floor.<fn>`
//! names exactly one opcode, emitted verbatim. Rather than a per-op match pile,
//! the scalar ISA is grouped by the Cranelift *format* it lowers through — the
//! shape that decides operand arity and how the opcode maps to an
//! [`InstBuilder`] call:
//!
//! - **[`Format::Binary`]** — `op(l, r)`: `iadd`/`isub`/…/`fadd`/`fdiv`.
//! - **[`Format::Unary`]** — `op(a)`: `ineg` / `bnot` / `fneg`.
//! - **[`Format::IntCompare`]** — `icmp(cc, l, r)`, the `icmp_<cc>` opcode split
//!   into the `icmp` instruction + its [`IntCC`] condition.
//! - **[`Format::FloatCompare`]** — `fcmp(cc, l, r)`, the `fcmp_<cc>` split.
//! - **[`Format::Convert`]** — the width coercions (`ireduce`/`sextend`/
//!   `uextend`); their target width is the leaf's RESULT type (`<From, To>`'s
//!   second turbofish), read off the FS4 width map by callee span.
//!
//! The memory tier (`load` / `store`) and the syscall tier live in
//! [`super::call`] / [`super::resolution`]; this module owns only the scalar
//! ISA. `is_machine_opcode` is the membership half — whether an opcode routes to
//! the machine-op emitter at all — and includes `load`/`store` (emitted in
//! [`super::call`]) so the resolution predicate stays in one place.

use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{InstBuilder, Value};
use cranelift_frontend::FunctionBuilder;
use cranelift_object::ObjectModule;

use ck_hir::Symbol;
use ck_lower::floor_ir::ExprId;

use super::value::emit_scalar_value;
use super::{CodegenError, LocalSlots, UnitMainBody, record_value};

/// The Cranelift instruction FORMAT a floor scalar-ISA opcode lowers through.
/// Selected once from the opcode by [`classify`]; each variant fixes the operand
/// arity and the emit strategy, and the exact leaf instruction is picked from
/// the opcode within that format.
pub(super) enum Format {
    /// Two operands → one result: `iadd`/`isub`/`imul`/the divides+remainders/
    /// the bitwise ops/the shifts/`fadd`/`fsub`/`fmul`/`fdiv`.
    Binary,
    /// One operand → one result: `ineg` / `bnot` / `fneg`.
    Unary,
    /// `icmp(cc, l, r)` — the `icmp_<cc>` opcode's condition.
    IntCompare(IntCC),
    /// `fcmp(cc, l, r)` — the `fcmp_<cc>` opcode's condition.
    FloatCompare(FloatCC),
    /// A width coercion (`ireduce` / `sextend` / `uextend`): the target width is
    /// the leaf's RESULT type (`<From, To>`'s `To`), read off the FS4 width map
    /// by callee span; the named opcode is emitted verbatim.
    Convert,
    /// The **signed-int → float** conversion leaf (`fcvt_from_sint`): one integer
    /// operand → one float result whose type is the pinned target `To` (the FIRST
    /// turbofish of `fcvt_from_sint::<To, From>`), read off the FS4 turbofish map
    /// like `load::<T>`. Cranelift's `fcvt_from_sint` needs the result type
    /// explicitly, so the target rides the same width channel the collapse
    /// generalized — no per-type dispatch, no guessed width.
    FromSint,
}

/// The two memory-tier floor opcodes (`Floor::load` / `Floor::store`) — the sole
/// fn-name-keyed machine-op leaves (they carry no scalar-ISA opcode). Named here
/// so [`super::call`]'s emit match keys off a constant, not a bare string literal
/// R5 would mistake for a type-name selection (`ck_driver`'s `R5_ABI_PATH` scans
/// `call.rs`; this module is off that path — opcode identity is its job).
pub(super) const OP_LOAD: &str = "load";
pub(super) const OP_STORE: &str = "store";

/// The **control-tier** floor opcode (`Floor::call_indirect`) — a call through a
/// function-pointer word, emitted as one Cranelift `call_indirect` under the
/// signature the leaf's own CkLang declaration states. Named here beside the
/// memory leaves for the same reason: [`super::call`]'s emit match keys off a
/// constant, never a bare string literal.
pub(super) const OP_CALL_INDIRECT: &str = "call_indirect";

/// Whether `op` routes to the machine-op emitter at all — the scalar ISA
/// ([`classify`]) plus the memory `load`/`store` and control `call_indirect`
/// leaves (emitted in [`super::call`]). Syscalls are NOT here; they fall
/// through to [`super::resolution::syscall_spec`].
#[must_use]
pub(super) fn is_machine_opcode(op: &str) -> bool {
    matches!(op, OP_LOAD | OP_STORE | OP_CALL_INDIRECT) || classify(op).is_some()
}

/// Select the Cranelift [`Format`] a scalar-ISA opcode lowers through, or `None`
/// for a non-scalar-ISA opcode (`load`/`store`/a syscall/an unknown).
pub(super) fn classify(op: &str) -> Option<Format> {
    if let Some(cc) = int_condcode(op) {
        return Some(Format::IntCompare(cc));
    }
    if let Some(cc) = float_condcode(op) {
        return Some(Format::FloatCompare(cc));
    }
    Some(match op {
        "iadd" | "isub" | "imul" | "imul_mod" | "sdiv" | "udiv" | "srem" | "urem" | "band"
        | "bor" | "bxor" | "ishl" | "sshr" | "ushr" | "fadd" | "fsub" | "fmul" | "fdiv" => {
            Format::Binary
        }
        "ineg" | "bnot" | "fneg" => Format::Unary,
        "ireduce" | "sextend" | "uextend" => Format::Convert,
        "fcvt_from_sint" => Format::FromSint,
        _ => return None,
    })
}

/// Emit a scalar-ISA leaf through its [`Format`] strategy: marshal the call
/// arguments through the shared scalar value frame ([`emit_scalar_value`]) and
/// emit the one verbatim Cranelift op. Returns the produced value (every scalar
/// leaf yields one). A wrong arity for the format is an honest `Unsupported`.
pub(super) fn emit(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    fmt: &Format,
    leaf: (&str, ck_span::Span),
    operands: (&[ExprId], &[Option<Symbol>]),
) -> Result<Value, CodegenError> {
    let (op, callee_span) = leaf;
    let (args, reshape) = operands;
    match fmt {
        Format::Binary => {
            let (l, r) = binary_operands(fb, module, inputs, locals, (args, reshape), callee_span)?;
            emit_binary(fb, op, l, r).ok_or(CodegenError::Unsupported(callee_span))
        }
        Format::Unary => {
            let [a] = args else {
                return Err(CodegenError::Unsupported(callee_span));
            };
            let a = emit_operand(fb, module, inputs, locals, (*a, operand_field(reshape, 0)))?;
            emit_unary(fb, op, a).ok_or(CodegenError::Unsupported(callee_span))
        }
        Format::IntCompare(cc) => {
            let (l, r) = binary_operands(fb, module, inputs, locals, (args, reshape), callee_span)?;
            Ok(fb.ins().icmp(*cc, l, r))
        }
        Format::FloatCompare(cc) => {
            let (l, r) = binary_operands(fb, module, inputs, locals, (args, reshape), callee_span)?;
            Ok(fb.ins().fcmp(*cc, l, r))
        }
        // A width coercion leaf (`ireduce` / `sextend` / `uextend`): one integer
        // operand → one integer of the pinned target `To` (the leaf's RESULT
        // type — `<From, To>`'s second turbofish — read off the FS4 width map by
        // callee span, exactly as [`Format::FromSint`] reads its `To`). The named
        // opcode is emitted verbatim (1:1); the target type is data, never a
        // per-type arm.
        Format::Convert => {
            let [a] = args else {
                return Err(CodegenError::Unsupported(callee_span));
            };
            let a = emit_operand(fb, module, inputs, locals, (*a, operand_field(reshape, 0)))?;
            let target = super::call::mem_scalar_type(inputs, callee_span)?;
            Ok(match op {
                "ireduce" => fb.ins().ireduce(target, a),
                "sextend" => fb.ins().sextend(target, a),
                "uextend" => fb.ins().uextend(target, a),
                _ => return Err(CodegenError::Unsupported(callee_span)),
            })
        }
        // `fcvt_from_sint::<To, From>(x)`: one integer operand → one float of the
        // pinned target `To`, read off the FS4 turbofish map (its FIRST turbofish
        // — the same channel `load::<T>`'s width rides). The op is emitted
        // verbatim; the target type is data, never a per-type arm.
        Format::FromSint => {
            let [a] = args else {
                return Err(CodegenError::Unsupported(callee_span));
            };
            let a = emit_operand(fb, module, inputs, locals, (*a, operand_field(reshape, 0)))?;
            let target = super::call::mem_scalar_type(inputs, callee_span)?;
            Ok(fb.ins().fcvt_from_sint(target, a))
        }
    }
}

/// Emit both operands of a two-operand format through the one generic value law.
/// `reshape[i]`, when `Some(field)`, projects that field off operand `i`'s call
/// argument (`base.offset`); otherwise the argument is emitted as-is.
fn binary_operands(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    operands: (&[ExprId], &[Option<Symbol>]),
    callee_span: ck_span::Span,
) -> Result<(Value, Value), CodegenError> {
    let (args, reshape) = operands;
    let [l, r] = args else {
        return Err(CodegenError::Unsupported(callee_span));
    };
    let l = emit_operand(fb, module, inputs, locals, (*l, operand_field(reshape, 0)))?;
    let r = emit_operand(fb, module, inputs, locals, (*r, operand_field(reshape, 1)))?;
    Ok((l, r))
}

/// The reshape field for operand `i`: `Some(&field)` when the driver settled a
/// projection there, else `None` (a bare-param pass-through). An empty / shorter
/// plan (no reshaping operand at `i`) reads as `None`.
fn operand_field(reshape: &[Option<Symbol>], i: usize) -> Option<&Symbol> {
    reshape.get(i).and_then(Option::as_ref)
}

/// Materialize one intrinsic-body operand into its single scalar word — the one
/// generic value law, record projection included. `None` field: emit the call
/// argument as-is ([`emit_scalar_value`], every 1:1 leaf). `Some(field)`: project
/// `field` off the argument's record ([`record_value::emit_record_field`]) — one
/// word. A non-record receiver, an absent field, or a multi-word field in this
/// scalar position is an upstream type error, surfaced as `Unsupported` (never a
/// silently taken word). `Floor::address_at`'s `base.offset` reaches here.
fn emit_operand(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    operand: (ExprId, Option<&Symbol>),
) -> Result<Value, CodegenError> {
    let (arg, field) = operand;
    let Some(field) = field else {
        return emit_scalar_value(fb, module, inputs, locals, arg);
    };
    let span = inputs.body.expr(arg).span;
    let mut out = Vec::new();
    let projected =
        record_value::emit_record_field(fb, module, inputs, locals, arg, *field, &mut out)?;
    match (projected, out.as_slice()) {
        (true, [word]) => Ok(*word),
        _ => Err(CodegenError::Unsupported(span)),
    }
}

/// Emit one two-operand arithmetic/bitwise/shift leaf verbatim. `None` for a
/// non-binary opcode (never reached: the caller classified [`Format::Binary`]).
fn emit_binary(fb: &mut FunctionBuilder, op: &str, l: Value, r: Value) -> Option<Value> {
    Some(match op {
        "iadd" => fb.ins().iadd(l, r),
        "isub" => fb.ins().isub(l, r),
        // The machine multiply IS the product modulo `2^size`, so the modular
        // leaf is the same one instruction; only `imul` is guarded
        // (`ck_lower::call_guard`).
        "imul" | "imul_mod" => fb.ins().imul(l, r),
        "sdiv" => fb.ins().sdiv(l, r),
        "udiv" => fb.ins().udiv(l, r),
        "srem" => fb.ins().srem(l, r),
        "urem" => fb.ins().urem(l, r),
        "band" => fb.ins().band(l, r),
        "bor" => fb.ins().bor(l, r),
        "bxor" => fb.ins().bxor(l, r),
        "ishl" => fb.ins().ishl(l, r),
        "sshr" => fb.ins().sshr(l, r),
        "ushr" => fb.ins().ushr(l, r),
        "fadd" => fb.ins().fadd(l, r),
        "fsub" => fb.ins().fsub(l, r),
        "fmul" => fb.ins().fmul(l, r),
        "fdiv" => fb.ins().fdiv(l, r),
        _ => return None,
    })
}

/// Emit one single-operand negate/complement leaf verbatim. `None` for a
/// non-unary opcode (never reached: the caller classified [`Format::Unary`]).
fn emit_unary(fb: &mut FunctionBuilder, op: &str, a: Value) -> Option<Value> {
    Some(match op {
        "ineg" => fb.ins().ineg(a),
        "bnot" => fb.ins().bnot(a),
        "fneg" => fb.ins().fneg(a),
        _ => return None,
    })
}

/// The [`IntCC`] an `icmp_<cc>` opcode names, or `None` for a non-`icmp_` opcode.
fn int_condcode(op: &str) -> Option<IntCC> {
    Some(match op.strip_prefix("icmp_")? {
        "eq" => IntCC::Equal,
        "ne" => IntCC::NotEqual,
        "slt" => IntCC::SignedLessThan,
        "sle" => IntCC::SignedLessThanOrEqual,
        "sgt" => IntCC::SignedGreaterThan,
        "sge" => IntCC::SignedGreaterThanOrEqual,
        "ult" => IntCC::UnsignedLessThan,
        "ule" => IntCC::UnsignedLessThanOrEqual,
        "ugt" => IntCC::UnsignedGreaterThan,
        "uge" => IntCC::UnsignedGreaterThanOrEqual,
        _ => return None,
    })
}

/// The [`FloatCC`] an `fcmp_<cc>` opcode names, or `None` for a non-`fcmp_`
/// opcode. The ordered conditions (`Ordered*`) match the floor's total-order
/// float comparisons.
fn float_condcode(op: &str) -> Option<FloatCC> {
    Some(match op.strip_prefix("fcmp_")? {
        "eq" => FloatCC::Equal,
        "ne" => FloatCC::NotEqual,
        "lt" => FloatCC::LessThan,
        "le" => FloatCC::LessThanOrEqual,
        "gt" => FloatCC::GreaterThan,
        "ge" => FloatCC::GreaterThanOrEqual,
        _ => return None,
    })
}
