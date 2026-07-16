//! The scalar `match` → **decision tree** desugaring (LC2) — the pass-side
//! replacement for the deleted `ck_codegen/src/match_expr.rs`.
//!
//! CkLang has no `if`: branching is `match` only, value position. The
//! desugaring lays exactly the CFG the old codegen module built by hand, but
//! as Floor IR the backend now walks mechanically:
//!
//! - The scrutinee is evaluated **once** into a synthetic local (a
//!   [`StmtKind::Let`]); every pattern test and binder bind reads it back.
//! - Each arm is tested in source order. A **literal** arm compares against
//!   its folded [`ConstVal`] (`true`/`false` → an `i8` `Bool`, else a base-10
//!   `Int`); a variant arm resolves through the driver's
//!   [`super::VariantFacts`]: over an **all-bare union** (R2d) the scrutinee
//!   IS its P2.3 tag word and the arm compares it immediately, while over a
//!   **mixed union** (LC5) the scrutinee is a tagged-record frame pointer —
//!   the test `Load`s the tag at offset 0, and a matched arm binds each
//!   payload subpattern (`Maybe::Some(x)`) with a `Load` at its slot's
//!   offset/repr (the per-union layout the driver computed); a **wildcard** /
//!   **binder** arm matches unconditionally (a binder binds the scrutinee's
//!   word first).
//! - A **`when` guard** (R2d) gets a guard block between the pattern test and
//!   the arm body: guard-false **falls through to the next arm's test block**,
//!   never the merge — so a guarded catch-all does not end the chain (TY7
//!   guarantees a later unguarded cover).
//! - Every arm's value jumps to a shared **merge block** whose one block param
//!   (a synthetic local) is the match's value.
//! - A chain with no unguarded catch-all ends its impossible fallthrough with
//!   [`Terminator::Trap`] (exhaustiveness is the front-end's guarantee — TY7 /
//!   E0719; the trap only keeps the CFG well-formed).
//!
//! **Block-order invariant:** codegen materializes a block's params from the
//! first jump into it and emits blocks in id order, so every predecessor of a
//! block must have a smaller id. The desugaring creates blocks in exactly the
//! order control reaches them (guard → arm body subtree → next test), and the
//! merge block **last** — after every arm exit that jumps to it.
//!
//! **Out of frame** (an honest [`LowerError`], never a half-lowered node): a
//! list / type-assert / `Rest` / parser-recovered pattern, a nested (non-
//! binder, non-wildcard) payload subpattern, and a mixed union whose layout
//! the driver marked inexpressible.

use ck_hir::{self as hir, ExprId as HirExprId, LocalId};
use ck_span::Span;
use ck_types::Ty;

use crate::floor_ir::{
    ConstVal, ExprId, ExprKind, LetBinding, ScalarBinOp, Stmt, StmtKind, Terminator,
};
use crate::layout::ValueRepr;

use super::{LowerError, Lowering, read_int};

/// How one in-frame arm selects the scrutinee — the reduction of the HIR
/// pattern to what the decision tree tests.
enum ArmTest {
    /// Compare the scrutinee against an immediate (a literal's folded value or
    /// an all-bare union variant's tag).
    Const(ConstVal),
    /// A mixed-union variant arm (LC5): the scrutinee is a tagged-record frame
    /// pointer — `Load` its tag word and compare against `tag`; a match binds
    /// each payload subpattern via its [`PayloadBind`].
    Payload {
        /// The variant's P2.3 tag, compared against the frame's tag word.
        tag: i64,
        /// The payload binder loads, in positional order (wildcard
        /// subpatterns bind nothing and contribute no entry).
        binds: Vec<PayloadBind>,
    },
    /// Match unconditionally, binding nothing.
    Wildcard,
    /// Match unconditionally, binding the scrutinee's word into this local
    /// (in scope for the arm's guard and body).
    Binder(LocalId),
}

/// One payload subpattern binder of a mixed-union arm: the binder's local, the
/// slot it loads (offset + repr, from the driver's per-union layout), and the
/// subpattern's span (the projection for the synthesized `Load`).
struct PayloadBind {
    local: LocalId,
    offset: u32,
    repr: ValueRepr,
    span: Span,
}

impl Lowering<'_> {
    /// Desugar a value-position `match` into the decision tree described in
    /// the module docs, returning a reference to the merge block's parameter —
    /// the match's value. Splits `self.current`; on return the current block
    /// is the merge block.
    pub(super) fn lower_match(
        &mut self,
        hid: HirExprId,
        scrutinee: HirExprId,
        arms: &[hir::Arm],
    ) -> Result<ExprId, LowerError> {
        let match_span = self.hir.expr(hid).span;
        // Reduce every pattern FIRST (the whole match is in or out of frame —
        // nothing half-lowered).
        let tests: Vec<ArmTest> = arms
            .iter()
            .map(|arm| self.arm_test(arm, match_span))
            .collect::<Result<_, _>>()?;

        // Evaluate the scrutinee once into a synthetic local; every test and
        // binder reads it back (the first test block dominates the chain).
        let scrut_span = self.hir.expr(scrutinee).span;
        let scrut_ty = self.types.types.get(&scrutinee).cloned();
        let scrut_value = self.lower_expr(scrutinee)?;
        let scrut_local = self.fresh_local();
        let block = self.current;
        self.builder.push_stmt(
            block,
            Stmt {
                kind: StmtKind::Let {
                    binding: LetBinding::Simple(Some(scrut_local)),
                    value: scrut_value,
                },
                span: scrut_span,
            },
        );

        // Lay the chain, collecting each arm's exit `(block, value)`; the
        // merge is created after every arm so its id is the highest.
        let mut arm_exits: Vec<(crate::floor_ir::BlockId, ExprId)> = Vec::new();
        let mut catch_all = false;
        for (arm, test) in arms.iter().zip(tests) {
            let scrut = (scrut_local, scrut_ty.as_ref());
            if self.lower_arm(arm, &test, scrut, &mut arm_exits)? {
                catch_all = true;
                break;
            }
        }
        // No unguarded catch-all: the front-end proved the closed set covered,
        // so the residual test block is unreachable — trap keeps it well-formed.
        if !catch_all {
            let end = self.current;
            self.builder.terminate(end, Terminator::Trap);
        }

        // The merge: one param (a synthetic local) carrying the match's value.
        let merge = self.builder.create_block(match_span);
        let result_local = self.fresh_local();
        self.builder.add_param(merge, result_local);
        for (block, value) in arm_exits {
            self.builder.terminate(
                block,
                Terminator::Jump {
                    block: merge,
                    args: vec![value],
                },
            );
        }
        self.current = merge;
        let result = self.builder.alloc(
            ExprKind::Ref(hir::Resolution::Local(result_local)),
            match_span,
        );
        self.record_type(result, hid);
        Ok(result)
    }

    /// Lay one arm of the chain from the current (test) block. Returns `true`
    /// when the arm is the terminal unguarded catch-all (the chain ends: no
    /// reachable arm follows). On a non-terminal arm, leaves the current block
    /// at the next arm's test block. Each arm's exit block + value is pushed
    /// onto `arm_exits` for the caller to wire to the merge.
    ///
    /// `scrut` is the scrutinee's synthetic local + its checked type (for the
    /// projection of the synthesized reads).
    fn lower_arm(
        &mut self,
        arm: &hir::Arm,
        test: &ArmTest,
        scrut: (LocalId, Option<&Ty>),
        arm_exits: &mut Vec<(crate::floor_ir::BlockId, ExprId)>,
    ) -> Result<bool, LowerError> {
        let (scrut_local, scrut_ty) = scrut;
        let pattern_span = arm.pattern.span;
        let body_span = self.hir.expr(arm.body).span;
        let residual = matches!(test, ArmTest::Wildcard | ArmTest::Binder(_));

        // The terminal unguarded catch-all: jump straight to the body.
        if residual && arm.guard.is_none() {
            self.lower_terminal_arm(arm, test, scrut, arm_exits)?;
            return Ok(true);
        }

        let test_block = self.current;
        // The block a successful pattern match hands control to: the guard
        // filter when guarded, else the arm body directly. Both a pattern miss
        // and a failed guard continue at the next test block (created LAST so
        // every predecessor precedes it).
        let matched = match arm.guard {
            Some(g) => self.builder.create_block(self.hir.expr(g).span),
            None => self.builder.create_block(body_span),
        };
        let mut guard_exit = None;
        if let Some(g) = arm.guard {
            self.current = matched;
            self.bind_arm_binder(test, scrut_local, scrut_ty, pattern_span);
            let cond = self.lower_expr(g)?;
            guard_exit = Some((self.current, cond));
        }
        let arm_block = match arm.guard {
            Some(_) => self.builder.create_block(body_span),
            None => matched,
        };
        self.current = arm_block;
        if arm.guard.is_none() {
            self.bind_arm_binder(test, scrut_local, scrut_ty, pattern_span);
        }
        let value = self.lower_expr(arm.body)?;
        arm_exits.push((self.current, value));

        // The next arm's test block — created after the whole arm subtree, so
        // its predecessors (the test + guard exits) all precede it.
        let next_test = self.builder.create_block(pattern_span);
        if residual {
            // A guarded residual matches unconditionally — straight to the guard.
            self.builder.terminate(
                test_block,
                Terminator::Jump {
                    block: matched,
                    args: vec![],
                },
            );
        } else {
            let cond = self.pattern_compare(test, scrut_local, scrut_ty, pattern_span);
            self.branch(test_block, cond, matched, next_test);
        }
        if let Some((block, cond)) = guard_exit {
            self.branch(block, cond, arm_block, next_test);
        }
        self.current = next_test;
        Ok(false)
    }

    /// Terminate `block` with a two-way [`Terminator::Branch`].
    fn branch(
        &mut self,
        block: crate::floor_ir::BlockId,
        cond: ExprId,
        then_block: crate::floor_ir::BlockId,
        else_block: crate::floor_ir::BlockId,
    ) {
        self.builder.terminate(
            block,
            Terminator::Branch {
                cond,
                then_block,
                else_block,
            },
        );
    }

    /// Lay the **terminal unguarded catch-all** arm: the current test block
    /// jumps unconditionally to the arm body (binding the binder first, if
    /// any); the chain ends — no reachable arm follows.
    fn lower_terminal_arm(
        &mut self,
        arm: &hir::Arm,
        test: &ArmTest,
        scrut: (LocalId, Option<&Ty>),
        arm_exits: &mut Vec<(crate::floor_ir::BlockId, ExprId)>,
    ) -> Result<(), LowerError> {
        let (scrut_local, scrut_ty) = scrut;
        let arm_block = self.builder.create_block(self.hir.expr(arm.body).span);
        let from = self.current;
        self.builder.terminate(
            from,
            Terminator::Jump {
                block: arm_block,
                args: vec![],
            },
        );
        self.current = arm_block;
        self.bind_arm_binder(test, scrut_local, scrut_ty, arm.pattern.span);
        let value = self.lower_expr(arm.body)?;
        arm_exits.push((self.current, value));
        Ok(())
    }

    /// Push the arm's binds into the current block, if the arm binds: a binder
    /// arm binds the scrutinee's word; a mixed-union payload arm (LC5) binds
    /// each payload subpattern with a `Load` off the scrutinee frame at its
    /// slot. In scope for the arm's guard and body (the bind block dominates
    /// both).
    fn bind_arm_binder(
        &mut self,
        test: &ArmTest,
        scrut_local: LocalId,
        scrut_ty: Option<&Ty>,
        span: Span,
    ) {
        match test {
            ArmTest::Binder(local) => {
                let scrut_ref = self.scrut_ref(scrut_local, scrut_ty, span);
                let block = self.current;
                self.builder.push_stmt(
                    block,
                    Stmt {
                        kind: StmtKind::Let {
                            binding: LetBinding::Simple(Some(*local)),
                            value: scrut_ref,
                        },
                        span,
                    },
                );
            }
            ArmTest::Payload { binds, .. } => {
                for bind in binds {
                    self.bind_payload_load(bind, scrut_local, scrut_ty);
                }
            }
            ArmTest::Const(_) | ArmTest::Wildcard => {}
        }
    }

    /// Bind one payload subpattern: `let <binder> = Load(scrut, slot)`, typed
    /// with the binder's TY7-checked type (the locals table) and spanned at
    /// the subpattern (the projection).
    fn bind_payload_load(
        &mut self,
        bind: &PayloadBind,
        scrut_local: LocalId,
        scrut_ty: Option<&Ty>,
    ) {
        let addr = self.scrut_ref(scrut_local, scrut_ty, bind.span);
        let load = self.builder.alloc(
            ExprKind::Load {
                addr,
                offset: bind.offset,
                repr: bind.repr.clone(),
            },
            bind.span,
        );
        if let Some(ty) = self.types.locals.get(&bind.local) {
            self.builder.record_type(load, ty.clone());
        }
        let block = self.current;
        self.builder.push_stmt(
            block,
            Stmt {
                kind: StmtKind::Let {
                    binding: LetBinding::Simple(Some(bind.local)),
                    value: load,
                },
                span: bind.span,
            },
        );
        self.local_words
            .insert(bind.local, bind.repr.word_count() as usize);
    }

    /// The pattern test's compare, spanned at the pattern (the projection): a
    /// literal / all-bare-variant arm compares the scrutinee word against its
    /// folded constant; a mixed-union arm (LC5) `Load`s the tag word off the
    /// scrutinee's tagged-record frame first, then compares it against the
    /// arm's tag — both a primitive [`ExprKind::ScalarOp`] equality.
    fn pattern_compare(
        &mut self,
        test: &ArmTest,
        scrut_local: LocalId,
        scrut_ty: Option<&Ty>,
        span: Span,
    ) -> ExprId {
        let scrut_ref = self.scrut_ref(scrut_local, scrut_ty, span);
        let (scrutinee, konst) = match test {
            ArmTest::Const(value) => {
                let konst = self.builder.alloc(ExprKind::Const(value.clone()), span);
                if let ConstVal::Bool(_) = value {
                    let bool_ty = self.builder.bool_ty();
                    self.builder.record_type(konst, bool_ty);
                }
                (scrut_ref, konst)
            }
            ArmTest::Payload { tag, .. } => {
                let tag_load = self.builder.alloc(
                    ExprKind::Load {
                        addr: scrut_ref,
                        offset: 0,
                        repr: ValueRepr::Int,
                    },
                    span,
                );
                let int_ty = self.builder.int_ty();
                self.builder.record_type(tag_load, int_ty);
                let konst = self
                    .builder
                    .alloc(ExprKind::Const(ConstVal::int_word(*tag)), span);
                (tag_load, konst)
            }
            ArmTest::Wildcard | ArmTest::Binder(_) => {
                unreachable!("pattern_compare called on a residual (wildcard / binder) arm")
            }
        };
        let cmp = self.builder.alloc(
            ExprKind::ScalarOp {
                op: ScalarBinOp::Eq,
                ty: ck_hir::LeafRepr::word_int(),
                a: scrutinee,
                b: konst,
            },
            span,
        );
        let bool_ty = self.builder.bool_ty();
        self.builder.record_type(cmp, bool_ty);
        cmp
    }

    /// A synthesized read of the scrutinee's synthetic local, spanned `span`
    /// and carrying the scrutinee's checked type (derived-type discipline).
    fn scrut_ref(&mut self, scrut_local: LocalId, scrut_ty: Option<&Ty>, span: Span) -> ExprId {
        let id = self
            .builder
            .alloc(ExprKind::Ref(hir::Resolution::Local(scrut_local)), span);
        if let Some(ty) = scrut_ty {
            self.builder.record_type(id, ty.clone());
        }
        id
    }

    /// Reduce one arm's **pattern** to its [`ArmTest`], or the honest error
    /// when the pattern is outside the frame — a list / type-assert / `Rest` /
    /// recovered pattern, or a nested payload subpattern (the whole match errs
    /// at `match_span`, mirroring the pre-LC2 whole-match `Unsupported`).
    fn arm_test(&self, arm: &hir::Arm, match_span: Span) -> Result<ArmTest, LowerError> {
        let span = arm.pattern.span;
        match &arm.pattern.kind {
            hir::PatternKind::Wildcard => Ok(ArmTest::Wildcard),
            hir::PatternKind::Binder(local) => Ok(ArmTest::Binder(*local)),
            hir::PatternKind::Literal => Ok(ArmTest::Const(read_pattern_const(self.src, span)?)),
            hir::PatternKind::Variant { subpatterns } => {
                self.variant_arm_test(subpatterns, span, match_span)
            }
            _ => Err(LowerError::UnsupportedMatch(match_span)),
        }
    }

    /// Reduce a variant arm through the driver's facts: over an all-bare union
    /// the arm compares the immediate P2.3 tag word (R2d, unchanged); over a
    /// mixed union it becomes an [`ArmTest::Payload`] — tag `Load` + compare,
    /// with each binder/wildcard subpattern zipped against the variant's
    /// payload slots (LC5). An unresolved head, an inexpressible union layout,
    /// or a nested subpattern is the honest error.
    fn variant_arm_test(
        &self,
        subpatterns: &[hir::Pattern],
        span: Span,
        match_span: Span,
    ) -> Result<ArmTest, LowerError> {
        let vid = self
            .variant_facts
            .arm_variant(span)
            .ok_or(LowerError::MissingVariantTag(span))?;
        let tag = self
            .variant_facts
            .tag(vid)
            .ok_or(LowerError::MissingVariantTag(span))?;
        if !self.variant_facts.is_mixed(vid) {
            // An all-bare union's scrutinee IS its tag word (P2.3) — the
            // immediate compare, bit-for-bit the R2d path. A subpattern over
            // it cannot type-check; rejecting is defensive.
            if !subpatterns.is_empty() {
                return Err(LowerError::UnsupportedMatch(match_span));
            }
            return Ok(ArmTest::Const(ConstVal::int_word(tag)));
        }
        let layout = self
            .variant_facts
            .layout(vid)
            .ok_or(LowerError::PayloadLayout(span))?;
        if subpatterns.len() != layout.slots.len() {
            return Err(LowerError::PayloadLayout(span));
        }
        let mut binds = Vec::new();
        for (sub, slot) in subpatterns.iter().zip(&layout.slots) {
            match sub.kind {
                hir::PatternKind::Binder(local) => binds.push(PayloadBind {
                    local,
                    offset: slot.offset,
                    repr: slot.repr.clone(),
                    span: sub.span,
                }),
                hir::PatternKind::Wildcard => {}
                _ => return Err(LowerError::UnsupportedMatch(match_span)),
            }
        }
        Ok(ArmTest::Payload { tag, binds })
    }
}

/// Fold a literal pattern's constant from its source text: `true` / `false`
/// are the `i8` `Bool` immediates (matching the `i8` a comparison scrutinee
/// carries); every other literal pattern is a base-10 `Int`.
fn read_pattern_const(src: &str, span: Span) -> Result<ConstVal, LowerError> {
    let text = src
        .get(span.start.0 as usize..span.end.0 as usize)
        .map(str::trim)
        .ok_or(LowerError::IntLiteral(span))?;
    match text {
        "true" => Ok(ConstVal::Bool(true)),
        "false" => Ok(ConstVal::Bool(false)),
        _ => read_int(src, span).map(ConstVal::int_word),
    }
}
