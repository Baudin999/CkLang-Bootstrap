//! The **branch primitive** — value-position `match` codegen (slice R2b).
//!
//! CkLang has no `if`: branching is `match` only, and only in value / tail
//! position. This module lowers a [`floor_ir::ExprKind::Match`] over a **scalar**
//! scrutinee (a `Bool` from a comparison like `a > b`, or an `Int`) to Cranelift
//! blocks + conditional branches + a merge block whose block-parameter carries the
//! match's value:
//!
//! - The scrutinee is evaluated **once** into a scalar word (an `i8` `Bool`, an
//!   `i64` `Int`) through the locals-aware [`record::emit_scalar_value`].
//! - Each arm is tested in source order. A **literal** arm emits `icmp eq
//!   scrutinee, <const>` and a `brif` to the arm's block or the next test block;
//!   a **wildcard** / **binder** arm is an unconditional `jump` to its block (a
//!   binder first binds the scrutinee's word into the R2a `LocalSlots`).
//! - Each arm block emits its body — through [`super::emit_block_value`], so a
//!   binder is in scope and a nested block / match lowers too — and `jump`s to a
//!   shared **merge** block, passing the value as a block argument. The merge
//!   block's parameter is the match's result value.
//!
//! **Exhaustiveness is the front-end's guarantee** (TY7 / E0719): this pass does
//! not re-check it. But Cranelift needs every block terminated, so a match with no
//! catch-all — one the front-end proved exhaustive over a closed set (`true` /
//! `false`) — still has its impossible fallthrough terminated with a `trap`; that
//! path is never taken.
//!
//! **Deferred to R2c** (never reaches here — the whole match lowers to
//! `ExprKind::Unsupported`): payload destructuring, `when` guards, variant / list
//! / type-assert patterns, String-literal patterns.

use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{Block, BlockArg, InstBuilder, TrapCode, Type, Value};
use cranelift_frontend::FunctionBuilder;
use cranelift_object::ObjectModule;

use ck_hir::LocalId;
use ck_span::Span;

use crate::floor_ir::{ArmPattern, ExprId, ExprKind, MatchArm};

use super::{CodegenError, LocalSlots, UnitMainBody, record};

/// The user trap code the impossible exhaustive-match fallthrough carries. The
/// front-end proved the closed tag set covered (TY7 / E0719), so this block is
/// unreachable; the trap only keeps the CFG well-formed.
const EXHAUSTIVE_FALLTHROUGH: TrapCode = TrapCode::unwrap_user(1);

/// Emit a value-position `match` (R2b): evaluate the scrutinee once, dispatch each
/// arm in order (`icmp` + `brif` for a literal, an unconditional `jump` for a
/// wildcard / binder), and merge the selected arm's value through a merge-block
/// parameter — the match's result value. A no-catch-all match terminates its
/// impossible fallthrough with a [`trap`](EXHAUSTIVE_FALLTHROUGH).
///
/// `match_id` must name a [`ExprKind::Match`] node; the caller
/// ([`super::emit_block_value`]) routes here only for that kind.
///
/// # Errors
/// [`CodegenError::Unsupported`] if `match_id` is not a `Match` node or an arm body
/// / scrutinee falls outside the scalar frame; [`CodegenError::IntLiteral`] for a
/// literal pattern whose span text is neither `true` / `false` nor an integer.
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

    // Evaluate the scrutinee ONCE into a scalar word (a `Bool` `i8`, an `Int`
    // `i64`); every literal test and a binder bind read this single value.
    let scrut = record::emit_scalar_value(fb, module, inputs, locals, *scrutinee)?;
    let scrut_ty = fb.func.dfg.value_type(scrut);

    // Lay the sequential dispatch chain first (it moves the builder cursor), then
    // emit each arm's body in its own block — a binder binds the scrutinee's word
    // before its body so a `Ref`-to-local read finds it (R2a `LocalSlots`) — and
    // jump to the merge with the value. The merge param is the match's value.
    let merge = fb.create_block();
    let targets = dispatch_arms(fb, inputs.src, arms, (scrut, scrut_ty))?;
    let mut result_ty: Option<Type> = None;
    for (block, body, binder) in &targets {
        fb.switch_to_block(*block);
        if let Some(local) = binder {
            locals.insert(*local, vec![scrut]);
        }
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
/// each arm's `(block, body, binder)` for the caller to fill: a **literal** arm
/// emits `icmp eq scrutinee, <const>` + a `brif` to the arm block or the next test
/// block; a **wildcard** / **binder** arm is an unconditional `jump` and ends the
/// chain (exhaustiveness — no reachable arm follows a catch-all). Each arm / test
/// block has one predecessor, so both seal immediately. A chain with no catch-all
/// terminates its impossible fallthrough with a [`trap`](EXHAUSTIVE_FALLTHROUGH)
/// (the front-end proved the closed set covered). `scalar` is `(scrutinee, type)`.
fn dispatch_arms(
    fb: &mut FunctionBuilder,
    src: &str,
    arms: &[MatchArm],
    scalar: (Value, Type),
) -> Result<Vec<(Block, ExprId, Option<LocalId>)>, CodegenError> {
    let (scrut, scrut_ty) = scalar;
    let mut targets = Vec::with_capacity(arms.len());
    let mut catch_all = false;
    for arm in arms {
        let arm_block = fb.create_block();
        if let ArmPattern::Literal { span } = &arm.pattern {
            let expected = fb.ins().iconst(scrut_ty, read_pattern_const(src, *span)?);
            let hit = fb.ins().icmp(IntCC::Equal, scrut, expected);
            let next = fb.create_block();
            fb.ins().brif(hit, arm_block, &[], next, &[]);
            fb.seal_block(arm_block);
            fb.seal_block(next);
            fb.switch_to_block(next);
            targets.push((arm_block, arm.body, None));
            continue;
        }
        // A wildcard / binder is the residual catch-all: branch unconditionally and
        // end the chain. A binder also records the scrutinee-binding local.
        fb.ins().jump(arm_block, &[]);
        fb.seal_block(arm_block);
        let binder = match &arm.pattern {
            ArmPattern::Binder(local) => Some(*local),
            _ => None,
        };
        targets.push((arm_block, arm.body, binder));
        catch_all = true;
        break;
    }
    if !catch_all {
        fb.ins().trap(EXHAUSTIVE_FALLTHROUGH);
    }
    Ok(targets)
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
