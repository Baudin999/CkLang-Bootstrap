//! The scalar `match` → **decision tree** desugaring (LC2) — the pass-side
//! replacement for the deleted `ck_codegen/src/match_expr.rs`.
//!
//! `match` is CkLang's one branch primitive — in value, tail, and statement
//! position — and surface `if` is sugar over it (`ck_resolve`'s
//! `lower/if_lower.rs`), so everything below carries both. The desugaring lays
//! exactly the CFG the old codegen module built by hand, but as Floor IR the
//! backend now walks mechanically:
//!
//! - The scrutinee is evaluated **once** into a synthetic local (a
//!   [`StmtKind::Let`]); every pattern test and binder bind reads it back.
//! - Each arm is tested in source order. A **literal** arm compares against its
//!   folded [`ConstVal`]; a variant arm resolves through the driver's
//!   [`super::VariantFacts`] — an **all-bare union** (R2d) scrutinee IS its P2.3
//!   tag word (immediate compare), a **mixed union** (LC5) is a tagged-record
//!   frame whose tag `Load`s at offset 0 and whose matched arm binds each
//!   payload subpattern with a `Load` at its slot; a **type-assert** arm over an
//!   `or`-union scrutinee (UN1) tests that frame's tag word against each member
//!   the asserted type covers — one block per tag, a miss falling to the next —
//!   and binds the payload; a **wildcard** / **binder** arm matches
//!   unconditionally (a binder binds the scrutinee's word first).
//! - An arm value is **lifted into the match's `or`-union frame** when the match
//!   is typed at one (UN1, `union_lower`): that is where `if cond { T } else
//!   { E }` — the whole surface of a `-> T or E` body — constructs the union.
//! - A **`when` guard** (R2d) gets a guard block between the pattern test and
//!   the arm body: guard-false **falls through to the next arm's test block**,
//!   never the merge — so a guarded catch-all does not end the chain (TY7
//!   guarantees a later unguarded cover).
//! - Every arm's value jumps to a shared **merge block** whose first block param
//!   is the match's value; each in-scope `let mut` local threads through a
//!   further merge param (the register law, `mut_lower`) — the value's shape
//!   generalized to a vector, seeded by every arm's carried backing.
//! - **A statement match carries no value at all** (the guard form). An arm
//!   body that is a block with no tail expression produces nothing — `Unit` is
//!   absence in the Floor IR, not a zero-width value (a `Unit` fn is
//!   `Terminator::Return(None)`, and [`crate::layout::ValueRepr`] has no `Unit`
//!   variant). When EVERY arm is valueless the merge takes **no value param**
//!   and the match itself yields `None`; the CFG is otherwise identical. This
//!   is what makes an `else`-less `if` — a guard — lower: it needs a branch,
//!   not a value, and asking it for one is what used to make the shape
//!   unlowerable. The front end's arm-type union guarantees arms do not mix
//!   value with valueless, and a mix is a [`LowerError::MixedArmValues`] rather
//!   than a silently dropped branch.
//! - A chain with no unguarded catch-all ends its impossible fallthrough with
//!   [`Terminator::Trap`] (exhaustiveness is the front-end's guarantee — TY7 /
//!   E0719; the trap only keeps the CFG well-formed).
//!
//! **Block-order invariant:** codegen materializes a block's params from the
//! first jump into it and emits blocks in id order, so every predecessor must
//! have a smaller id. The desugaring creates blocks in the order control reaches
//! them (guard → arm body subtree → next test), and the merge block **last**.
//!
//! **Out of frame** (an honest [`LowerError`], never a half-lowered node): a
//! list / `Rest` / parser-recovered pattern, a binder-less or non-union type
//! assert, a nested payload subpattern, a mixed union whose layout the driver
//! marked inexpressible, and an arm value that cannot be lifted into the
//! match's union frame ([`LowerError::UnionValue`]).

use ck_hir::{self as hir, ExprId as HirExprId, LocalId};
use ck_span::Span;
use ck_types::Ty;

use crate::floor_ir::{BlockId, ExprId, ExprKind, LetBinding, Stmt, StmtKind, Terminator};

use super::match_test::ArmTest;
use super::{LowerError, Lowering};

/// The scrutinee a chain tests: its synthetic local and its checked type (for
/// the projection of every synthesized read).
type Scrut<'t> = (LocalId, Option<&'t Ty>);

/// One arm's exit for the merge: its exit block, the value it produced (`None`
/// for a statement arm — see [`Lowering::lower_match`]), and the carried `let
/// mut` backings live there (parallel to the match's threaded set — the
/// register law, `mut_lower`). `carry` is filled by the caller after the arm
/// lowers.
struct ArmExit {
    block: crate::floor_ir::BlockId,
    value: Option<ExprId>,
    carry: Vec<LocalId>,
}

impl Lowering<'_> {
    /// Desugar a `match` into the decision tree described in the module docs.
    /// Returns a reference to the merge block's value param, or `None` when
    /// every arm is a statement (a valueless block) — the guard form, whose
    /// merge takes no value param. Splits `self.current`; on return the current
    /// block is the merge. Every in-scope `let mut` local threads through the
    /// merge (the register law, `mut_lower`): each arm lowers from the
    /// pre-match state and carries its exit value out; the merge unifies them.
    pub(super) fn lower_match(
        &mut self,
        hid: HirExprId,
        scrutinee: HirExprId,
        arms: &[hir::Arm],
    ) -> Result<Option<ExprId>, LowerError> {
        let match_span = self.hir.expr(hid).span;
        // Reduce every pattern FIRST (the whole match is in or out of frame).
        // A type-assert arm tests the scrutinee's `or`-union frame, so the
        // reduction needs the scrutinee's CHECKED type — read here, before the
        // scrutinee is lowered, since both come from the same side table.
        let checked = self.types.types.get(&scrutinee).cloned();
        let tests: Vec<ArmTest> = arms
            .iter()
            .map(|arm| self.arm_test(arm, checked.as_ref(), match_span))
            .collect::<Result<_, _>>()?;
        let (scrut_local, scrut_ty) = self.eval_scrutinee(scrutinee)?;
        // The mut locals threaded across the merge + their pre-match values;
        // every arm restores to these before lowering (the total law). The merge
        // is created after every arm so its id is the highest.
        let threaded = self.mut_locals.in_scope();
        let entry = self.mut_locals.snapshot(&threaded);
        let mut arm_exits: Vec<ArmExit> = Vec::new();
        let mut catch_all = false;
        for (arm, test) in arms.iter().zip(tests) {
            self.mut_locals.restore(&threaded, &entry);
            let scrut = (scrut_local, scrut_ty.as_ref());
            let terminal = self.lower_arm(hid, arm, &test, scrut, &mut arm_exits)?;
            if let Some(exit) = arm_exits.last_mut() {
                exit.carry = self.mut_locals.snapshot(&threaded);
            }
            if terminal {
                catch_all = true;
                break;
            }
        }
        // No unguarded catch-all: the residual test block is unreachable (the
        // front-end proved the set covered) — trap keeps it well-formed.
        if !catch_all {
            let end = self.current;
            self.builder.terminate(end, Terminator::Trap);
        }
        self.build_merge(hid, match_span, &threaded, arm_exits)
    }

    /// A `match` in **value position**: the merge-param reference, or the
    /// honest `Unsupported` when the match is the statement form and has no
    /// value to give. The positions that tolerate absence — a statement, a
    /// block's tail, another arm's body — call [`Self::lower_optional_value`]
    /// instead and keep the `None`.
    pub(super) fn lower_match_value(
        &mut self,
        hid: HirExprId,
        scrutinee: HirExprId,
        arms: &[hir::Arm],
        span: Span,
    ) -> Result<ExprId, LowerError> {
        if let Some(value) = self.lower_match(hid, scrutinee, arms)? {
            return Ok(value);
        }
        let id = self.builder.alloc(ExprKind::Unsupported, span);
        self.record_type(id, hid);
        Ok(id)
    }

    /// Evaluate the scrutinee once into a synthetic local; every pattern test
    /// and binder reads it back (the first test block dominates the chain).
    /// Returns the local and the scrutinee's checked type (for the projection
    /// of the synthesized reads).
    fn eval_scrutinee(
        &mut self,
        scrutinee: HirExprId,
    ) -> Result<(LocalId, Option<Ty>), LowerError> {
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
        Ok((scrut_local, scrut_ty))
    }

    /// Build the merge block: its params are the match's value (omitted for the
    /// statement form — see [`Self::lower_match`]) followed by one per threaded
    /// `let mut` local; each arm jumps in with its exit value and carried
    /// backings. On return the current block is the merge and every threaded
    /// local points at its merge param.
    fn build_merge(
        &mut self,
        hid: HirExprId,
        match_span: Span,
        threaded: &[LocalId],
        arm_exits: Vec<ArmExit>,
    ) -> Result<Option<ExprId>, LowerError> {
        // Value or statement is a property of the WHOLE match: the front end's
        // arm-type union proves the arms agree, so a mix here is a pass bug or
        // an unchecked body — an honest error, never a dropped branch.
        let valued = arm_exits.iter().any(|e| e.value.is_some());
        if valued && arm_exits.iter().any(|e| e.value.is_none()) {
            return Err(LowerError::MixedArmValues(match_span));
        }
        let merge = self.builder.create_block(match_span);
        let result_local = valued.then(|| {
            let local = self.fresh_local();
            self.builder.add_param(merge, local);
            local
        });
        let mut merge_params = Vec::with_capacity(threaded.len());
        for _ in threaded {
            let p = self.fresh_local();
            self.builder.add_param(merge, p);
            self.local_words.insert(p, 1);
            merge_params.push(p);
        }
        for exit in arm_exits {
            let mut args: Vec<ExprId> = exit.value.into_iter().collect();
            for &b in &exit.carry {
                args.push(self.local_ref(b, match_span));
            }
            self.builder
                .terminate(exit.block, Terminator::Jump { block: merge, args });
        }
        self.mut_locals.restore(threaded, &merge_params);
        self.current = merge;
        Ok(result_local.map(|local| {
            let result = self
                .builder
                .alloc(ExprKind::Ref(hir::Resolution::Local(local)), match_span);
            self.record_type(result, hid);
            result
        }))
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
        hid: HirExprId,
        arm: &hir::Arm,
        test: &ArmTest,
        scrut: Scrut<'_>,
        arm_exits: &mut Vec<ArmExit>,
    ) -> Result<bool, LowerError> {
        let pattern_span = arm.pattern.span;
        let body_span = self.hir.expr(arm.body).span;
        let residual = matches!(test, ArmTest::Wildcard | ArmTest::Binder(_));

        // The terminal unguarded catch-all: jump straight to the body.
        if residual && arm.guard.is_none() {
            self.lower_terminal_arm(hid, arm, test, scrut, arm_exits)?;
            return Ok(true);
        }

        let test_block = self.current;
        // A union-member arm tests one tag per block, so its extra test blocks
        // are created HERE — before `matched` — to keep the block-order
        // invariant (every predecessor's id precedes its successor's).
        let extra = self.extra_test_blocks(test, pattern_span);
        // The block a successful pattern match hands control to: the guard
        // filter when guarded, else the arm body directly. Both a pattern miss
        // and a failed guard continue at the next test block (created LAST so
        // every predecessor precedes it).
        let matched = match arm.guard {
            Some(g) => self.builder.create_block(self.hir.expr(g).span),
            None => self.builder.create_block(body_span),
        };
        let guard_exit = self.lower_arm_guard(arm, test, scrut, matched)?;
        let arm_block = match arm.guard {
            Some(_) => self.builder.create_block(body_span),
            None => matched,
        };
        self.current = arm_block;
        if arm.guard.is_none() {
            self.bind_arm_binder(test, scrut.0, scrut.1, pattern_span);
        }
        self.push_arm_exit(hid, arm.body, arm_exits)?;

        // The next arm's test block — created after the whole arm subtree, so
        // its predecessors (the test + guard exits) all precede it.
        let next_test = self.builder.create_block(pattern_span);
        if residual {
            // A guarded residual matches unconditionally — straight to the guard.
            self.jump(test_block, matched);
        } else {
            let chain = (test_block, extra.as_slice());
            self.lay_pattern_test(test, chain, scrut, (matched, next_test), pattern_span);
        }
        if let Some((block, cond)) = guard_exit {
            self.branch(block, cond, arm_block, next_test);
        }
        self.current = next_test;
        Ok(false)
    }

    /// The extra test blocks a **union-member** arm needs: one per member tag
    /// past the first, since the frame's tag word is compared to each in turn
    /// (an asserted `data` union covers every one of its variants).
    fn extra_test_blocks(&mut self, test: &ArmTest, span: Span) -> Vec<BlockId> {
        let ArmTest::UnionMember { tags, .. } = test else {
            return Vec::new();
        };
        (1..tags.len())
            .map(|_| self.builder.create_block(span))
            .collect()
    }

    /// Lay one arm's pattern test over its block chain: a union-member arm
    /// tests one tag per block, each miss falling to the next and the last miss
    /// to `next_test`; every other arm is the one compare on its single block.
    fn lay_pattern_test(
        &mut self,
        test: &ArmTest,
        chain: (BlockId, &[BlockId]),
        scrut: Scrut<'_>,
        targets: (BlockId, BlockId),
        span: Span,
    ) {
        let (matched, next_test) = targets;
        let ArmTest::UnionMember { tags, .. } = test else {
            let cond = self.pattern_compare(test, scrut.0, scrut.1, span);
            self.branch(chain.0, cond, matched, next_test);
            return;
        };
        let blocks: Vec<BlockId> = std::iter::once(chain.0)
            .chain(chain.1.iter().copied())
            .collect();
        for (i, &block) in blocks.iter().enumerate() {
            let cond = self.union_tag_compare(scrut, tags[i], span);
            let miss = blocks.get(i + 1).copied().unwrap_or(next_test);
            self.branch(block, cond, matched, miss);
        }
    }

    /// Lower a guarded arm's `when` filter into the matched block (the binder
    /// binds first — it is in scope for the guard), returning the guard's exit
    /// block + condition. `None` for an unguarded arm.
    fn lower_arm_guard(
        &mut self,
        arm: &hir::Arm,
        test: &ArmTest,
        scrut: Scrut<'_>,
        matched: BlockId,
    ) -> Result<Option<(BlockId, ExprId)>, LowerError> {
        let Some(guard) = arm.guard else {
            return Ok(None);
        };
        self.current = matched;
        self.bind_arm_binder(test, scrut.0, scrut.1, arm.pattern.span);
        let cond = self.lower_expr(guard)?;
        Ok(Some((self.current, cond)))
    }

    /// Lower an arm's body and record its exit: its block, the value it
    /// produced — lifted into the match's `or`-union frame when the match is
    /// typed at one (UN1, `union_lower`) — and a placeholder carry the caller
    /// fills from the mut-local snapshot.
    fn push_arm_exit(
        &mut self,
        hid: HirExprId,
        body: HirExprId,
        arm_exits: &mut Vec<ArmExit>,
    ) -> Result<(), LowerError> {
        let value = self.lower_optional_value(body)?;
        let value = self.lift_arm_value(value, body, hid)?;
        arm_exits.push(ArmExit {
            block: self.current,
            value,
            carry: Vec::new(),
        });
        Ok(())
    }

    /// Lift an arm's value into the match's `or`-union frame: when the match is
    /// typed at a union across families, an arm that produced ONE member (or a
    /// narrower union of the same members) is re-presented in the union's frame
    /// — the construction half of UN1. Every other match passes its arm values
    /// through untouched.
    fn lift_arm_value(
        &mut self,
        value: Option<ExprId>,
        body: HirExprId,
        hid: HirExprId,
    ) -> Result<Option<ExprId>, LowerError> {
        let (Some(value), Some(frame)) = (value, self.union_frame_at(hid)) else {
            return Ok(value);
        };
        let span = self.hir.expr(body).span;
        let from = self
            .types
            .types
            .get(&body)
            .cloned()
            .ok_or(LowerError::UnionValue(span))?;
        self.lift_into_union(value, &from, (hid, &frame), span)
            .map(Some)
    }

    /// Terminate `block` with an unconditional [`Terminator::Jump`].
    fn jump(&mut self, block: BlockId, target: BlockId) {
        self.builder.terminate(
            block,
            Terminator::Jump {
                block: target,
                args: vec![],
            },
        );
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
        hid: HirExprId,
        arm: &hir::Arm,
        test: &ArmTest,
        scrut: Scrut<'_>,
        arm_exits: &mut Vec<ArmExit>,
    ) -> Result<(), LowerError> {
        let arm_block = self.builder.create_block(self.hir.expr(arm.body).span);
        let from = self.current;
        self.jump(from, arm_block);
        self.current = arm_block;
        self.bind_arm_binder(test, scrut.0, scrut.1, arm.pattern.span);
        self.push_arm_exit(hid, arm.body, arm_exits)
    }
}
