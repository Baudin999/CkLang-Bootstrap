//! The loop desugaring (MA1.2) — `while<N>` through LC2 Floor-core blocks
//! with a back-edge, the `byte_copy_loop` (LC4) shape generalized to a user
//! body. ZERO new codegen: the emitted CFG is ordinary
//! `Branch`/`Jump`/`ScalarOp` blocks the mechanical walker already handles.
//!
//! ```text
//! entry:        Jump head(0, …mut)               (…mut = every in-scope `let
//! head(i, …mut): cond = <condition exprs>         mut` local, threaded through
//!               Branch cond ? guard : exit        the head as a register — the
//! guard:        ok = i < N                        register law, `mut_lower`)
//!               Branch ok ? body : exceeded
//! exceeded:     Call(Bounds::exceeded)           (REAL CkLang raise —
//!               <post-call raise check>           IterationBound::Exceeded)
//!               Trap                              (unreachable: it always raises)
//! body:         <body block's statements>        (its own LC10 scope: defers
//!               Jump head(i + 1, …mut)            run per iteration)
//! exit:         (reads a carried `let mut` past the loop as its head param —
//!                the head dominates the exit)
//! ```
//!
//! **The bound is ENFORCED, not advisory** (the bounded-everything family's
//! uniform rule — `rec<N>` → `StackOverflow`, arena → OOM): iteration `N + 1`
//! beginning while the condition still holds calls the live stdlib's
//! `Bounds::exceeded`, whose `Panic::raise(IterationBound::Exceeded, …)`
//! rides the LC10 machinery — trappable, and untrapped it crashes the actor
//! at the boundary (exit 101). An UNARMED [`super::BoundsFacts`] (no live
//! `Bounds.ck` in the closure) errors honestly instead of lowering an
//! unenforced bound.
//!
//! **Arena sizing** (`plan.md` §4, the loop-sizing rule): while lowering the
//! condition + body, [`super::Lowering::loop_factor`] is multiplied by the
//! declared bound, so every arena-allocation site inside prices × the bound
//! in the footprint walk ([`crate::arena`]); the CONDITION runs once more
//! than the body in the worst case (`N` passes + the final exit/exceeded
//! evaluation), so its sites price × (N + 1). Nested loops multiply. Frame
//! slots (`FrameAlloc`) stay ×1 by construction — Cranelift stack slots
//! reuse per iteration.

use ck_hir::{ExprId as HirExprId, ItemRef, Resolution};

use ck_span::Span;

use crate::floor_ir::{BlockId, ConstVal, ExprId, ExprKind, ScalarBinOp, StmtKind, Terminator};

use super::mut_lower::LoopCarry;
use super::{LowerError, Lowering};

/// The five blocks of a `while<N>` CFG frame: head / guard / exceeded / body /
/// exit (see [`Lowering::open_while_frame`]).
type WhileBlocks = (BlockId, BlockId, BlockId, BlockId, BlockId);

impl Lowering<'_> {
    /// Desugar a `while<N> condition { body }` (see the module docs). Splits
    /// the current block; on return the current block is the loop's exit.
    /// The returned id is a `Unit`-position dummy constant (a loop is a
    /// statement — its value is never read).
    pub(super) fn lower_while_loop(
        &mut self,
        hid: HirExprId,
        bound: Option<u64>,
        condition: HirExprId,
        body: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        // A parser-recovered missing/malformed bound (E0123/E0124 already
        // diagnosed) or an unarmed closure (no live `Bounds.ck`) cannot lower
        // an ENFORCED bound — the honest error, never an unbounded spin.
        let Some(bound) = bound else {
            return Err(LowerError::LoopUnsupported(span));
        };
        if self.bounds_facts.exceeded_target().is_none() {
            return Err(LowerError::LoopUnsupported(span));
        }

        let ((head, guard, exceeded, body_block, exit), i, carry) = self.open_while_frame(span);

        // head: the condition, re-evaluated per iteration. Its own lowering
        // may split blocks (a match-condition), so the Branch lands on
        // whatever block the evaluation ends in. Sized × (bound + 1): the
        // condition runs once more than the body in the worst case.
        self.current = head;
        let outer_factor = self.loop_factor;
        self.loop_factor = outer_factor.saturating_mul(bound.saturating_add(1));
        let cond = self.lower_expr(condition)?;
        self.loop_factor = outer_factor;
        self.builder.terminate(
            self.current,
            Terminator::Branch {
                cond,
                then_block: guard,
                else_block: exit,
            },
        );

        self.emit_bound_guard((guard, body_block, exceeded), (i, bound), span)?;
        self.emit_loop_back_edge(
            (body_block, head),
            (i, body),
            (bound, outer_factor),
            &carry,
            span,
        )?;
        // exit: the value read past the loop is the head param that rode the
        // condition-false edge out (the head dominates the exit), so repoint the
        // carried locals at their head params for the exit block.
        self.point_carry_to_params(&carry);

        // exit: the loop is a statement — its value is a never-read dummy.
        self.current = exit;
        let dummy = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(0)), span);
        self.record_type(dummy, hid);
        Ok(dummy)
    }

    /// Create the `while` CFG frame — head / guard / exceeded / body / exit
    /// blocks, the counter param seeded to 0 by the entry jump, and the
    /// register-law carry (every in-scope `let mut` local threaded through the
    /// head AFTER the counter, seeded from its pre-loop value — `mut_lower`). On
    /// return the carried locals point at their head params, ready for the
    /// condition and body to read the threaded registers.
    fn open_while_frame(&mut self, span: Span) -> (WhileBlocks, ck_hir::LocalId, LoopCarry) {
        let head = self.builder.create_block(span);
        let guard = self.builder.create_block(span);
        let exceeded = self.builder.create_block(span);
        let body_block = self.builder.create_block(span);
        let exit = self.builder.create_block(span);
        let i = self.fresh_local();
        self.builder.add_param(head, i);
        self.local_words.insert(i, 1);
        let carry = self.open_loop_carry(head);
        // entry: Jump head(0, <pre-loop mut values>) — the counter param plus
        // every carried local's value BEFORE the loop (the first-jump param rule).
        let zero = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(0)), span);
        let mut args = vec![zero];
        args.extend(self.carry_refs(&carry, span));
        let entry = self.current;
        self.builder
            .terminate(entry, Terminator::Jump { block: head, args });
        self.point_carry_to_params(&carry);
        ((head, guard, exceeded, body_block, exit), i, carry)
    }

    /// Fill the guard + exceeded blocks: `i < N ? body : exceeded`, and the
    /// exceeded path's injected `Call(Bounds::exceeded)` — the REAL CkLang
    /// raise — plus the sanctioned post-call check (the `arena_alloc_local`
    /// precedent). The fall-through after the check is unreachable (the
    /// callee always raises), so it Traps like an exhaustive match's
    /// impossible arm. `blocks` is `(guard, body_block, exceeded)`.
    fn emit_bound_guard(
        &mut self,
        blocks: (BlockId, BlockId, BlockId),
        counter: (ck_hir::LocalId, u64),
        span: Span,
    ) -> Result<(), LowerError> {
        let (guard, body_block, exceeded) = blocks;
        let (i, bound) = counter;
        self.current = guard;
        let i_read = self.local_ref(i, span);
        let n = self.builder.alloc(
            ExprKind::Const(ConstVal::int_word(i64::try_from(bound).unwrap_or(i64::MAX))),
            span,
        );
        let ok = self.builder.alloc(
            ExprKind::ScalarOp {
                op: ScalarBinOp::Lt,
                ty: ck_hir::LeafRepr::word_int(),
                a: i_read,
                b: n,
            },
            span,
        );
        let bool_ty = self.builder.bool_ty();
        self.builder.record_type(ok, bool_ty);
        self.builder.terminate(
            guard,
            Terminator::Branch {
                cond: ok,
                then_block: body_block,
                else_block: exceeded,
            },
        );
        self.current = exceeded;
        let exceeded_fn = self
            .bounds_facts
            .exceeded_target()
            .ok_or(LowerError::LoopUnsupported(span))?;
        let callee = self.builder.alloc(
            ExprKind::Ref(Resolution::Item(ItemRef::Fn(exceeded_fn))),
            span,
        );
        let call = self.builder.alloc(
            ExprKind::Call {
                callee,
                args: Vec::new(),
            },
            span,
        );
        self.push_stmt(StmtKind::Expr(call), span);
        self.emit_post_call_check(span)?;
        self.builder.terminate(self.current, Terminator::Trap);
        Ok(())
    }

    /// Fill the loop body block (its own LC10 scope — defers run per
    /// iteration) and the back-edge `Jump head(i + 1)`. The body's
    /// arena-allocation sites price × the declared bound (nested loops
    /// multiply through `factors = (bound, outer_factor)`).
    fn emit_loop_back_edge(
        &mut self,
        blocks: (BlockId, BlockId),
        vars: (ck_hir::LocalId, HirExprId),
        factors: (u64, u64),
        carry: &LoopCarry,
        span: Span,
    ) -> Result<(), LowerError> {
        let (body_block, head) = blocks;
        let (i, body) = vars;
        let (bound, outer_factor) = factors;
        self.current = body_block;
        self.loop_factor = outer_factor.saturating_mul(bound);
        let _ = self.lower_expr(body)?;
        self.loop_factor = outer_factor;
        let i_again = self.local_ref(i, span);
        let one = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(1)), span);
        let next = self.builder.alloc(
            ExprKind::ScalarOp {
                op: ScalarBinOp::Add,
                ty: ck_hir::LeafRepr::word_int(),
                a: i_again,
                b: one,
            },
            span,
        );
        // The back-edge re-seeds the head params: the counter's `i + 1`, then
        // each carried local's post-body value (the register law's total rule).
        let mut args = vec![next];
        args.extend(self.carry_refs(carry, span));
        self.builder
            .terminate(self.current, Terminator::Jump { block: head, args });
        Ok(())
    }
}

impl Lowering<'_> {
    /// Desugar a `for pattern in iterable { body }` (MA1.2b). Two iterable
    /// shapes lower — both **statically bounded**, so no runtime bound guard
    /// is needed (bounded by construction, unlike `while<N>`'s enforced
    /// declaration):
    ///
    /// * a **literal-endpoint integer range** `a..b` / `a..=b` — the trip
    ///   count folds at compile time (the sizing bound);
    /// * a **list LITERAL** — the element count is the literal's length.
    ///
    /// Anything else — above all a list-typed local/param — is an honest
    /// [`LowerError::ForIterable`]: a list value carries NO runtime length
    /// (one buffer-pointer word, LC4), so dynamic-length iteration cannot
    /// lower without guessing; it awaits the list-length materialization
    /// slice.
    pub(super) fn lower_for_loop(
        &mut self,
        hid: HirExprId,
        pattern: &ck_hir::Pattern,
        iterable: HirExprId,
        body: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        match self.hir.expr(iterable).kind {
            ck_hir::ExprKind::Range {
                start,
                end,
                inclusive,
            } => self.lower_for_range(hid, pattern, (start, end, inclusive), body),
            ck_hir::ExprKind::List { .. } => self.lower_for_list(hid, pattern, iterable, body),
            _ => Err(LowerError::ForIterable(span)),
        }
    }

    /// A `for` over `a..b` / `a..=b` with LITERAL `Int` endpoints: the CFG is
    /// the `while` shape minus the bound guard — `entry: Jump head(a)`,
    /// `head(i): Branch (i < b | i <= b) ? body : exit`, the binder bound to
    /// `i`, the back-edge `Jump head(i + 1)`. The static trip count
    /// (`max(0, b − a (+1))`) is the body's sizing factor. A non-literal
    /// endpoint is an honest [`LowerError::ForIterable`] — a runtime-endpoint
    /// range has no static trip count for bounded-everything to price.
    fn lower_for_range(
        &mut self,
        hid: HirExprId,
        pattern: &ck_hir::Pattern,
        range: (HirExprId, HirExprId, bool),
        body: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let (start, end, inclusive) = range;
        let span = self.hir.expr(hid).span;
        let a = self.literal_endpoint(start)?;
        let b = self.literal_endpoint(end)?;
        let raw = if inclusive { b - a + 1 } else { b - a };
        let trip = u64::try_from(raw).unwrap_or(0);
        let (head, body_block, exit, i) = self.loop_frame(span);
        let carry = self.open_loop_carry(head);
        let op = if inclusive {
            ScalarBinOp::Le
        } else {
            ScalarBinOp::Lt
        };
        self.emit_loop_head((head, body_block, exit), i, (a, b, op), (&carry, span));
        self.point_carry_to_params(&carry);

        // body: binder = i, the body block, the back-edge. Sized × trip.
        self.current = body_block;
        let element = self.local_ref(i, span);
        self.bind_loop_pattern(pattern, element, span)?;
        let outer = self.loop_factor;
        self.emit_loop_back_edge((body_block, head), (i, body), (trip, outer), &carry, span)?;
        self.point_carry_to_params(&carry);

        self.current = exit;
        let dummy = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(0)), span);
        self.record_type(dummy, hid);
        Ok(dummy)
    }

    /// A `for` over a list LITERAL: build the buffer once (outside the loop —
    /// its allocation prices ×1), then iterate `0..count` loading the element
    /// at `buffer + i × stride` into the binder. Scalar (one-word) elements
    /// only — a `String` (two words) or record element is an honest
    /// [`LowerError::ForIterable`] until the wide-element slice.
    fn lower_for_list(
        &mut self,
        hid: HirExprId,
        pattern: &ck_hir::Pattern,
        iterable: HirExprId,
        body: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let ck_hir::ExprKind::List { elements } = &self.hir.expr(iterable).kind else {
            return Err(LowerError::ForIterable(span));
        };
        let count = u64::try_from(elements.len()).unwrap_or(u64::MAX);
        let (buffer, _count, shape) = self.lower_list_literal(iterable)?;
        let super::list_lower::ListShape::Scalar(repr) = shape else {
            return Err(LowerError::ForIterable(span));
        };
        if repr.word_count() != 1 {
            return Err(LowerError::ForIterable(span));
        }
        let stride = repr.byte_width();
        let (head, body_block, exit, i) = self.loop_frame(span);
        let carry = self.open_loop_carry(head);
        let count_i64 = i64::try_from(count).unwrap_or(i64::MAX);
        self.emit_loop_head(
            (head, body_block, exit),
            i,
            (0, count_i64, ScalarBinOp::Lt),
            (&carry, span),
        );
        self.point_carry_to_params(&carry);

        // body: binder = Load(buffer + i × stride), the body, the back-edge.
        self.current = body_block;
        let base = self.local_ref(buffer, span);
        let index = self.local_ref(i, span);
        let addr = self.builder.alloc(
            ExprKind::Offset {
                base,
                index,
                stride,
            },
            span,
        );
        let element = self.builder.alloc(
            ExprKind::Load {
                addr,
                offset: 0,
                repr,
            },
            span,
        );
        self.bind_loop_pattern(pattern, element, span)?;
        let outer = self.loop_factor;
        self.emit_loop_back_edge((body_block, head), (i, body), (count, outer), &carry, span)?;
        self.point_carry_to_params(&carry);

        self.current = exit;
        let dummy = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(0)), span);
        self.record_type(dummy, hid);
        Ok(dummy)
    }

    /// The shared statically-bounded loop head: `entry: Jump head(from)`,
    /// then `head(i): Branch (i <op> to) ? body : exit` — the `for` shape
    /// (no runtime guard; the trip count is static by construction).
    fn emit_loop_head(
        &mut self,
        blocks: (BlockId, BlockId, BlockId),
        i: ck_hir::LocalId,
        range: (i64, i64, ScalarBinOp),
        carry: (&LoopCarry, Span),
    ) {
        let (head, body_block, exit) = blocks;
        let (from, to, op) = range;
        let (carry, span) = carry;
        let from_const = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(from)), span);
        // entry: Jump head(from, <pre-loop mut values>) — the counter seed plus
        // every carried `let mut` local's value before the loop (`mut_lower`).
        let mut args = vec![from_const];
        args.extend(self.carry_refs(carry, span));
        let entry = self.current;
        self.builder
            .terminate(entry, Terminator::Jump { block: head, args });
        self.current = head;
        let i_read = self.local_ref(i, span);
        let to_const = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(to)), span);
        let cond = self.builder.alloc(
            ExprKind::ScalarOp {
                op,
                ty: ck_hir::LeafRepr::word_int(),
                a: i_read,
                b: to_const,
            },
            span,
        );
        let bool_ty = self.builder.bool_ty();
        self.builder.record_type(cond, bool_ty);
        self.builder.terminate(
            head,
            Terminator::Branch {
                cond,
                then_block: body_block,
                else_block: exit,
            },
        );
    }

    /// The shared loop frame: head (with the counter param) / body / exit
    /// blocks plus the synthetic counter local.
    fn loop_frame(&mut self, span: Span) -> (BlockId, BlockId, BlockId, ck_hir::LocalId) {
        let head = self.builder.create_block(span);
        let body_block = self.builder.create_block(span);
        let exit = self.builder.create_block(span);
        let i = self.fresh_local();
        self.builder.add_param(head, i);
        self.local_words.insert(i, 1);
        (head, body_block, exit, i)
    }

    /// Bind the `for` binder pattern to the element value: a bare binder
    /// takes a simple `Let`, a wildcard binds nothing; any other pattern
    /// (destructures over scalar elements are vacuous or not yet lowerable)
    /// is an honest error.
    fn bind_loop_pattern(
        &mut self,
        pattern: &ck_hir::Pattern,
        element: ExprId,
        span: Span,
    ) -> Result<(), LowerError> {
        match pattern.kind {
            ck_hir::PatternKind::Binder(local) => {
                self.push_stmt(
                    StmtKind::Let {
                        binding: crate::floor_ir::LetBinding::Simple(Some(local)),
                        value: element,
                    },
                    span,
                );
                self.local_words.insert(local, 1);
                Ok(())
            }
            ck_hir::PatternKind::Wildcard => Ok(()),
            _ => Err(LowerError::ForIterable(pattern.span)),
        }
    }

    /// A range endpoint's folded literal value: the HIR node must be an `Int`
    /// LITERAL (manifest — the static trip count is the sizing bound); any
    /// other expression is an honest [`LowerError::ForIterable`].
    fn literal_endpoint(&mut self, endpoint: HirExprId) -> Result<i64, LowerError> {
        let node = self.hir.expr(endpoint);
        match node.kind {
            ck_hir::ExprKind::Lit(ck_hir::Lit::Int) => {
                super::literals::read_int(self.src, node.span)
            }
            _ => Err(LowerError::ForIterable(node.span)),
        }
    }
}
