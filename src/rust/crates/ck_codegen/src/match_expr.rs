//! The **branch primitive** — value-position `match` codegen (slices R2b + R2d).
//!
//! CkLang has no `if`: branching is `match` only, and only in value / tail
//! position. This module lowers a [`floor_ir::ExprKind::Match`] over a **scalar**
//! scrutinee (a `Bool` from a comparison like `a > b`, an `Int`, or a bare-variant
//! tag word) to Cranelift blocks + conditional branches + a merge block whose
//! block-parameter carries the match's value:
//!
//! - The scrutinee is evaluated **once** into a scalar word (an `i8` `Bool`, an
//!   `i64` `Int` / variant tag) through the locals-aware [`record::emit_scalar_value`].
//! - Each arm is tested in source order. A **literal** arm emits `icmp eq
//!   scrutinee, <const>` and a `brif`; a **bare-variant** arm (R2d) is the same
//!   shape, but the constant is the variant's P2.3 tag, looked up in the
//!   driver-threaded [`MatchArmTags`](super::MatchArmTags) map by pattern span
//!   (the head `TypeId` is not in the HIR, so codegen cannot resolve it —
//!   `ck_lower ↛ ck_resolve`); a **wildcard** / **binder** arm matches
//!   unconditionally (a binder first binds the scrutinee's word into the R2a
//!   `LocalSlots`).
//! - A **`when` guard** (R2d) inserts a *guard block* between the pattern test and
//!   the arm body: after the pattern matches, the guard bool is evaluated
//!   (locals-aware — a binder is in scope), and `brif guard -> body, else -> next`.
//!   A `false` guard **falls through to the next arm** (not to the merge), so a
//!   guarded catch-all does *not* end the chain — unlike an unguarded one. TY7
//!   guarantees a following unguarded cover exists (a guarded arm never counts
//!   toward exhaustiveness).
//! - Each arm block emits its body — through [`super::emit_block_value`], so a
//!   binder is in scope and a nested block / match lowers too — and `jump`s to a
//!   shared **merge** block, passing the value as a block argument. The merge
//!   block's parameter is the match's result value.
//!
//! **Exhaustiveness is the front-end's guarantee** (TY7 / E0719): this pass does
//! not re-check it. But Cranelift needs every block terminated, so a match with no
//! unguarded catch-all — one the front-end proved exhaustive over a closed set
//! (`true` / `false`, or a `data` union's tags) — still has its impossible
//! fallthrough terminated with a `trap`; that path is never taken.
//!
//! **Deferred** (never reaches here — the whole match lowers to
//! `ExprKind::Unsupported`): variant-**payload** destructuring (`Some(x)`), which
//! needs a payload-variant layout that does not exist yet (P2.3 is a lone tag);
//! `TypeAssert` / list / String-literal patterns; nested patterns.

use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{Block, BlockArg, InstBuilder, TrapCode, Type, Value};
use cranelift_frontend::FunctionBuilder;
use cranelift_object::ObjectModule;

use ck_span::Span;

use ck_lower::floor_ir::{ArmPattern, ExprId, ExprKind, MatchArm};

use super::{CodegenError, LocalSlots, UnitMainBody, record};

/// The user trap code the impossible exhaustive-match fallthrough carries. The
/// front-end proved the closed tag set covered (TY7 / E0719), so this block is
/// unreachable; the trap only keeps the CFG well-formed.
const EXHAUSTIVE_FALLTHROUGH: TrapCode = TrapCode::unwrap_user(1);

/// Emit a value-position `match` (R2b / R2d): evaluate the scrutinee once,
/// dispatch each arm in order, and merge the selected arm's value through a
/// merge-block parameter — the match's result value. A chain with no unguarded
/// catch-all terminates its impossible fallthrough with a
/// [`trap`](EXHAUSTIVE_FALLTHROUGH).
///
/// `match_id` must name a [`ExprKind::Match`] node; the caller
/// ([`super::emit_block_value`]) routes here only for that kind.
///
/// # Errors
/// [`CodegenError::Unsupported`] if `match_id` is not a `Match` node, an arm body
/// / scrutinee / guard falls outside the scalar frame, or a bare-variant arm has
/// no tag in the driver's map; [`CodegenError::IntLiteral`] for a literal pattern
/// whose span text is neither `true` / `false` nor an integer.
pub(super) fn emit_match_value(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &mut LocalSlots,
    match_id: ExprId,
) -> Result<Value, CodegenError> {
    let node = inputs.body.expr(match_id);
    let ExprKind::Match { scrutinee, arms } = &node.kind else {
        return Err(CodegenError::Unsupported(node.span));
    };

    // Evaluate the scrutinee ONCE into a scalar word (a `Bool` `i8`, an `Int` /
    // variant-tag `i64`); every pattern test and a binder bind read this value.
    let scrut = record::emit_scalar_value(fb, module, inputs, locals, *scrutinee)?;
    let scrut_ty = fb.func.dfg.value_type(scrut);

    // Lay the sequential dispatch chain (it moves the builder cursor, binds each
    // binder into `locals`, and emits guards), then emit each arm's body in its
    // own block and jump to the merge with the value. The merge param is the
    // match's value.
    let merge = fb.create_block();
    let targets = dispatch_arms(fb, module, inputs, locals, arms, (scrut, scrut_ty))?;
    let mut result_ty: Option<Type> = None;
    for (block, body) in &targets {
        fb.switch_to_block(*block);
        let value = super::emit_block_value(fb, module, inputs, locals, *body)?;
        result_ty.get_or_insert(fb.func.dfg.value_type(value));
        fb.ins().jump(merge, &[BlockArg::Value(value)]);
    }
    let result_ty = result_ty.ok_or(CodegenError::Unsupported(node.span))?;

    // The merge block's predecessors (all arm blocks) are known now, so it seals.
    let result = fb.append_block_param(merge, result_ty);
    fb.seal_block(merge);
    fb.switch_to_block(merge);
    Ok(result)
}

/// Lay down the sequential arm-dispatch chain from the current block, returning
/// each arm's `(arm_block, body)` for the caller to fill. Per arm:
///
/// - A **literal** / **bare-variant** arm emits `icmp eq scrutinee, <const>` +
///   `brif` to its match target or the next-test block; a **wildcard** / **binder**
///   arm matches unconditionally (a binder records the scrutinee-binding local,
///   in scope for the guard *and* the body).
/// - An **unguarded** wildcard / binder is the residual catch-all: it ends the
///   chain (no reachable arm follows a catch-all).
/// - A **guarded** arm inserts a guard block after its pattern test: the guard
///   bool is evaluated and `brif`s to the arm body or the next-test block. A
///   guarded catch-all therefore does *not* end the chain — matching may fall
///   through — so the walk continues past it (TY7 guarantees a later unguarded
///   cover).
///
/// A chain with no unguarded catch-all terminates its impossible fallthrough with
/// a [`trap`](EXHAUSTIVE_FALLTHROUGH). `scalar` is `(scrutinee, type)`.
fn dispatch_arms(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &mut LocalSlots,
    arms: &[MatchArm],
    scalar: (Value, Type),
) -> Result<Vec<(Block, ExprId)>, CodegenError> {
    let (scrut, scrut_ty) = scalar;
    let mut targets = Vec::with_capacity(arms.len());
    let mut catch_all = false;
    for arm in arms {
        let arm_block = fb.create_block();
        // A binder binds the scrutinee's word — in scope for the guard and body.
        if let ArmPattern::Binder(local) = &arm.pattern {
            locals.insert(*local, vec![scrut]);
        }
        let residual = matches!(arm.pattern, ArmPattern::Wildcard | ArmPattern::Binder(_));

        // An UNGUARDED residual is the terminal catch-all: branch and end the chain.
        if residual && arm.guard.is_none() {
            fb.ins().jump(arm_block, &[]);
            fb.seal_block(arm_block);
            targets.push((arm_block, arm.body));
            catch_all = true;
            break;
        }

        // The block a successful pattern-match hands control to: the guard filter
        // when guarded, else the arm body directly. Everything past this arm
        // continues at `next_test` (a pattern miss or a failed guard both land there).
        let guard_block = arm.guard.map(|_| fb.create_block());
        let matched = guard_block.unwrap_or(arm_block);
        let next_test = fb.create_block();

        if residual {
            // A guarded residual matches unconditionally — straight to the guard.
            fb.ins().jump(matched, &[]);
        } else {
            let expected = fb
                .ins()
                .iconst(scrut_ty, arm_constant(inputs, &arm.pattern)?);
            let hit = fb.ins().icmp(IntCC::Equal, scrut, expected);
            fb.ins().brif(hit, matched, &[], next_test, &[]);
        }
        fb.seal_block(matched);

        if let Some(guard) = arm.guard {
            fb.switch_to_block(matched); // the guard block
            let guard_ok = super::emit_block_value(fb, module, inputs, locals, guard)?;
            fb.ins().brif(guard_ok, arm_block, &[], next_test, &[]);
            fb.seal_block(arm_block);
        }
        // `next_test` now has all its predecessors (a pattern miss and/or a failed
        // guard), so it seals; the next arm's test is laid from it.
        fb.seal_block(next_test);
        fb.switch_to_block(next_test);
        targets.push((arm_block, arm.body));
    }
    if !catch_all {
        fb.ins().trap(EXHAUSTIVE_FALLTHROUGH);
    }
    Ok(targets)
}

/// The scalar constant a non-residual arm pattern compares the scrutinee against:
/// a **literal** pattern reads it from source text at its span (the manifest-read
/// discipline); a **bare-variant** pattern (R2d) reads its P2.3 tag from the
/// driver-threaded [`MatchArmTags`](super::MatchArmTags) map by pattern span
/// (`ck_lower` cannot resolve the head `TypeId` itself). A residual pattern
/// (wildcard / binder) dispatches unconditionally and never reaches here — the
/// caller only calls this on its non-residual branch.
fn arm_constant(inputs: &UnitMainBody<'_>, pattern: &ArmPattern) -> Result<i64, CodegenError> {
    match pattern {
        ArmPattern::Literal { span } => read_pattern_const(inputs.src, *span),
        ArmPattern::Variant { span } => inputs
            .match_arm_tags
            .lookup(*span)
            .ok_or(CodegenError::Unsupported(*span)),
        // Unreachable by construction: the caller only calls this on its
        // non-residual branch (a residual pattern dispatches unconditionally).
        ArmPattern::Wildcard | ArmPattern::Binder(_) => {
            unreachable!("arm_constant called on a residual (wildcard / binder) pattern")
        }
    }
}

/// Recover a literal pattern's scalar constant from its source `span` — the
/// manifest-read discipline `read_int` uses for a `Lit` node (the value is not
/// stored on the pattern). A `Bool` pattern `true` / `false` is `1` / `0`; every
/// other literal pattern is parsed as a base-10 integer. Returned as an `i64`; the
/// caller's `iconst` narrows it to the scrutinee's Cranelift type (an `i8` `Bool`).
fn read_pattern_const(src: &str, span: Span) -> Result<i64, CodegenError> {
    let text = src
        .get(span.start.0 as usize..span.end.0 as usize)
        .map(str::trim)
        .ok_or(CodegenError::IntLiteral(span))?;
    match text {
        "true" => Ok(1),
        "false" => Ok(0),
        _ => text
            .parse::<i64>()
            .map_err(|_| CodegenError::IntLiteral(span)),
    }
}
