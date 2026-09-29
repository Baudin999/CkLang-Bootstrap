//! Non-local control (LC10): `raise` + `defer` + `trap` — the error-return
//! transform over the [`crate::raise_cell`] and the scope machinery it rides.
//!
//! **The mechanism (the pass's private choice; the §0-locked semantics are
//! the contract):** `Panic::raise(payload, hint)` stores the pending raise
//! into the program's one writable cell (tag word written last) and the
//! raising function exits through its registered `defer`s with a dummy
//! return value. Every **sanctioned** call to a may-raise fn (a statement, a
//! `let` initializer, or a block tail — anything else is an honest
//! [`LowerError::RaiseCallPosition`]) is followed by a pass-emitted check of
//! the cell's tag: pending → walk the enclosing scopes' events newest-first,
//! running each `defer` and testing each `trap` (a tag compare per matchable
//! type; the wildcard `trap(_)` / `trap(e: _)` matches unconditionally) —
//! a match jumps into the handler, no match falls off the frame with the
//! dummy return, propagating outward. The entry boundary (codegen's
//! `CrashSink`) reports an unhandled pending raise: the actor crashes (a
//! VALID outcome — supervisor + meta stream record why), a `fn main` exits
//! nonzero.
//!
//! **`defer` runs on BOTH exits:** the normal tail (the block's value is
//! bound to a temp first, then the defers run in reverse registration order)
//! and every propagation walk that leaves its scope.
//!
//! **`trap` dispatch** is by error type: the handler entry block is created
//! at registration; propagation walks jump into it (possibly backward —
//! param-less, so the block-order invariant holds); the handler clears the
//! tag, binds the binder from the cell's payload area (a one-word
//! bare-variant tag, or a record copied out into a fresh frame under the
//! driver-planned declaration-order layout), runs its body, then the defers
//! registered *before* it, and merges with the normal path at the end of the
//! trap's lexical scope (no resumption). Handlers are tested newest-first —
//! the lexically closest trap wins.
//!
//! **Honest scope-outs** (each a spanned [`LowerError`]): the three-arg
//! `raise` cause overload; a payload that is neither a bare-variant word nor
//! a driver-planned record of `Int`/`String` fields within the cell's
//! payload area; a may-raise call in an operand position; a `trap` binder
//! whose type has no facts (or a union mixing record shapes).

use std::sync::Arc;

use ck_hir::{self as hir, ExprId as HirExprId, ItemRef, LocalId};
use ck_span::Span;
use ck_types::Ty;

use crate::floor_ir::{BlockId, ExprId, ExprKind, LetBinding, StmtKind, Terminator};
use crate::raise_cell;

use super::raise_facts::{BinderShape, ErrValueShape, RaiseScope, ScopeEvent, TrapSite};
use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Register a `defer <expr>;` with the enclosing scope. Outside any scope
    /// (a bare-root mock initializer) it stays an honest
    /// [`StmtKind::Unsupported`].
    pub(super) fn register_defer(&mut self, e: HirExprId, span: Span) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.events.push(ScopeEvent::Defer(e, span));
        } else {
            self.push_stmt(StmtKind::Unsupported, span);
        }
    }

    /// Register a `trap (pat) { body }` with the enclosing scope: resolve the
    /// binder's tag set + shape and pre-create the handler entry block. On an
    /// unthreaded path (inert facts) the statement stays the pre-LC10 honest
    /// [`StmtKind::Unsupported`].
    pub(super) fn register_trap(
        &mut self,
        binder: Option<LocalId>,
        body: HirExprId,
        span: Span,
    ) -> Result<(), LowerError> {
        if self.raise_facts.is_inert() || self.scopes.is_empty() {
            self.push_stmt(StmtKind::Unsupported, span);
            return Ok(());
        }
        let (tags, shape) = self.trap_binder_facts(binder, span)?;
        let entry = self.builder.create_block(span);
        let site = TrapSite {
            entry,
            tags,
            binder,
            shape,
            body,
            span,
        };
        self.scopes
            .last_mut()
            .expect("checked above")
            .events
            .push(ScopeEvent::Trap(site));
        Ok(())
    }

    /// The tag set + binder shape a trap binder's declared type intercepts.
    /// The wildcard forms (`trap(_)`, `trap(e: _)` / `trap(e: Error)`) match
    /// any pending raise; a concrete type matches its facts' tag set; an
    /// `or`-union of bare shapes matches the union of its members' sets.
    fn trap_binder_facts(
        &self,
        binder: Option<LocalId>,
        span: Span,
    ) -> Result<(Option<Vec<i64>>, BinderShape), LowerError> {
        let Some(b) = binder else {
            return Ok((None, BinderShape::Word));
        };
        match self.types.locals.get(&b) {
            Some(Ty::Existential(_)) => Ok((None, BinderShape::Word)),
            Some(Ty::Nominal { id, .. }) => {
                let facts = self
                    .raise_facts
                    .type_facts(*id)
                    .ok_or(LowerError::TrapBinder(span))?;
                let shape = match &facts.shape {
                    ErrValueShape::Record(layout) => BinderShape::Record(Arc::clone(layout)),
                    ErrValueShape::Word => BinderShape::Word,
                    ErrValueShape::Inexpressible => {
                        return Err(LowerError::TrapBinder(span));
                    }
                };
                Ok((Some(facts.match_tags.clone()), shape))
            }
            Some(Ty::Union(members)) => {
                let mut tags = Vec::new();
                for member in members {
                    let Ty::Nominal { id, .. } = member else {
                        return Err(LowerError::TrapBinder(span));
                    };
                    let facts = self
                        .raise_facts
                        .type_facts(*id)
                        .ok_or(LowerError::TrapBinder(span))?;
                    // A union binder binds one word; a record member would
                    // need a per-member shape — out of the v0 frame.
                    if !matches!(facts.shape, ErrValueShape::Word) {
                        return Err(LowerError::TrapBinder(span));
                    }
                    tags.extend_from_slice(&facts.match_tags);
                }
                Ok((Some(tags), BinderShape::Word))
            }
            _ => Err(LowerError::TrapBinder(span)),
        }
    }

    /// Lower a block's statements + tail inside a fresh LC10 scope, returning
    /// the block's value. With no registered events this is exactly the
    /// pre-LC10 flatten (zero cost); with defers the tail is bound to a temp
    /// and the defers run in reverse after it; with traps the block's exits
    /// merge through a param block at the end of the trap's lexical scope.
    pub(super) fn lower_scope_block(
        &mut self,
        stmts: &[hir::Stmt],
        tail: Option<HirExprId>,
        span: Span,
    ) -> Result<Option<ExprId>, LowerError> {
        self.scopes.push(RaiseScope::default());
        // A `let mut` declared in this block leaves scope when the block ends
        // (the register law's lexical scoping — `mut_lower`).
        self.mut_locals.push_scope();
        let walked: Result<Option<ExprId>, LowerError> = (|| {
            for stmt in stmts {
                self.lower_stmt(stmt)?;
            }
            match tail {
                Some(t) => self.lower_tail(t),
                None => Ok(None),
            }
        })();
        self.mut_locals.pop_scope();
        let scope = self.scopes.pop().expect("scope pushed above");
        let value = walked?;
        self.finalize_scope(&scope, value, span)
    }

    /// Lower a block's tail expression. A tail that is a sanctioned may-raise
    /// call gets its post-call check here: a `Unit` call converts to an
    /// effect statement (tail `None`); a value call binds a temp so the check
    /// runs after the call and before the value is consumed.
    fn lower_tail(&mut self, t: HirExprId) -> Result<Option<ExprId>, LowerError> {
        // FC-a: a record-like tail (a headed literal, a `with`-update, a record
        // local) is materialized to a frame here, so the value returned is a
        // frame base the entry wrapper flattens to the record's crossing words —
        // exactly as a `let`-bound record materializes. A record-returning CALL
        // tail is not record-like; it falls through and its repacked result base
        // is returned the same way.
        if self.hir_record_like(t) {
            let span = self.hir.expr(t).span;
            let (base, _layout) = self.lower_record_like(t)?;
            let r = self.local_ref(base, span);
            self.record_type(r, t);
            return Ok(Some(r));
        }
        if !self.is_may_raise_call(t) {
            // A tail may legitimately produce nothing (a valueless block, a
            // statement match) — `lower_scope_block` already reports that as
            // `None`, so a `Unit`-tailed body needs no value to return.
            return self.lower_optional_value(t);
        }
        let span = self.hir.expr(t).span;
        self.checked_call_ok = Some(t);
        let id = self.lower_expr(t)?;
        if matches!(self.types.types.get(&t), Some(Ty::Unit)) {
            self.push_stmt(StmtKind::Expr(id), span);
            self.emit_post_call_check(span)?;
            return Ok(None);
        }
        let tmp = self.bind_temp(id, span);
        self.emit_post_call_check(span)?;
        let r = self.local_ref(tmp, span);
        self.record_type(r, t);
        Ok(Some(r))
    }

    /// Lower one `<expr>;` statement, with the post-call check when the
    /// expression is a sanctioned may-raise call.
    pub(super) fn lower_expr_stmt(&mut self, e: HirExprId, span: Span) -> Result<(), LowerError> {
        let checked = self.is_may_raise_call(e);
        if checked {
            self.checked_call_ok = Some(e);
        }
        // A statement match (the guard form) emits its whole CFG and yields no
        // value — there is nothing to push, and pushing a fake one would be the
        // dead word the `Unit`-is-absence law exists to avoid.
        if let Some(id) = self.lower_optional_value(e)? {
            self.push_stmt(StmtKind::Expr(id), span);
        }
        if checked {
            self.emit_post_call_check(span)?;
        }
        Ok(())
    }

    /// Whether `hid` is a call to a may-raise user fn (the calls the
    /// transform must follow with a cell check).
    pub(super) fn is_may_raise_call(&self, hid: HirExprId) -> bool {
        let hir::ExprKind::Call { callee, .. } = &self.hir.expr(hid).kind else {
            return false;
        };
        // A dispatched operation raises when its provider does
        // (`docs/08-errors.md`): the caller cannot tell a provider from a `fn`.
        match self.hir.expr(*callee).kind {
            hir::ExprKind::Ref(hir::Resolution::Item(ItemRef::Fn(f))) => {
                self.raise_facts.fn_may_raise(f)
            }
            hir::ExprKind::Ref(hir::Resolution::Op(op)) => self.raise_facts.op_may_raise(op),
            _ => false,
        }
    }

    /// Finalize a popped scope: run the normal-exit defers (reverse order,
    /// after the tail value is bound), then — when traps were installed —
    /// fill each handler and merge every exit at the end of the scope.
    fn finalize_scope(
        &mut self,
        scope: &RaiseScope,
        tail: Option<ExprId>,
        span: Span,
    ) -> Result<Option<ExprId>, LowerError> {
        if scope.events.is_empty() {
            return Ok(tail);
        }
        let has_defers = scope
            .events
            .iter()
            .any(|e| matches!(e, ScopeEvent::Defer(..)));
        let has_traps = scope
            .events
            .iter()
            .any(|e| matches!(e, ScopeEvent::Trap(_)));
        let tail_ty = tail.and_then(|v| self.builder.type_of(v).cloned());
        let mut value = tail;
        if has_defers {
            if let Some(v) = value {
                let tmp = self.bind_temp(v, span);
                value = Some(self.local_ref(tmp, span));
                if let (Some(id), Some(ty)) = (value, tail_ty.clone()) {
                    self.builder.record_type(id, ty);
                }
            }
            let defers: Vec<(HirExprId, Span)> = scope
                .events
                .iter()
                .rev()
                .filter_map(|e| match e {
                    ScopeEvent::Defer(d, s) => Some((*d, *s)),
                    ScopeEvent::Trap(_) => None,
                })
                .collect();
            for (d, s) in defers {
                self.emit_defer_expr(d, s)?;
            }
        }
        if !has_traps {
            return Ok(value);
        }
        // The merge at the end of the trap's lexical scope. One param when
        // the block has a value; the normal path always jumps first (its
        // block precedes the merge, so codegen materializes the params).
        let merge = self.builder.create_block(span);
        let param = value.is_some().then(|| {
            let p = self.fresh_local();
            self.builder.add_param(merge, p);
            self.local_words.insert(p, 1);
            p
        });
        let cur = self.current;
        self.builder.terminate(
            cur,
            Terminator::Jump {
                block: merge,
                args: value.into_iter().collect(),
            },
        );
        self.fill_trap_handlers(scope, merge, param.is_some())?;
        self.current = merge;
        Ok(param.map(|p| {
            let r = self.local_ref(p, span);
            if let Some(ty) = tail_ty {
                self.builder.record_type(r, ty);
            }
            r
        }))
    }

    /// Fill each installed trap's handler: clear the tag (the raise is
    /// handled), bind the binder from the cell, lower the body, run the
    /// defers registered before the trap (reverse), and jump to the merge.
    fn fill_trap_handlers(
        &mut self,
        scope: &RaiseScope,
        merge: BlockId,
        with_value: bool,
    ) -> Result<(), LowerError> {
        for (idx, event) in scope.events.iter().enumerate() {
            let ScopeEvent::Trap(site) = event else {
                continue;
            };
            self.current = site.entry;
            if let Some(b) = site.binder {
                self.bind_trap_binder(b, &site.shape, site.span);
            }
            let zero = self.int_const(0, site.span);
            self.cell_store(raise_cell::TAG, zero, site.span);
            // A handled raise leaves NO trail: the frames the walk recorded on
            // the way here describe a crash that is not happening, and a stale
            // count would make the next raise's report a splice of two.
            let empty = self.int_const(0, site.span);
            self.cell_store(raise_cell::TRAIL_DEPTH, empty, site.span);
            let hval = self.lower_expr(site.body)?;
            let prior: Vec<(HirExprId, Span)> = scope.events[..idx]
                .iter()
                .rev()
                .filter_map(|e| match e {
                    ScopeEvent::Defer(d, s) => Some((*d, *s)),
                    ScopeEvent::Trap(_) => None,
                })
                .collect();
            for (d, s) in prior {
                self.emit_defer_expr(d, s)?;
            }
            let args = if with_value { vec![hval] } else { vec![] };
            let cur = self.current;
            self.builder
                .terminate(cur, Terminator::Jump { block: merge, args });
        }
        Ok(())
    }

    /// Bind a trap binder from the cell's payload area: one word for a
    /// bare-variant / wildcard binder; a record copies out into a fresh
    /// frame under the driver-planned layout (field reads then lower exactly
    /// like any record-bound local).
    fn bind_trap_binder(&mut self, binder: LocalId, shape: &BinderShape, span: Span) {
        match shape {
            BinderShape::Word => {
                let word = self.cell_load(raise_cell::PAYLOAD, span);
                self.push_stmt(
                    StmtKind::Let {
                        binding: LetBinding::Simple(Some(binder)),
                        value: word,
                    },
                    span,
                );
                self.local_words.insert(binder, 1);
            }
            BinderShape::Record(layout) => {
                let alloc = self
                    .builder
                    .alloc(ExprKind::FrameAlloc { size: layout.size }, span);
                self.push_stmt(
                    StmtKind::Let {
                        binding: LetBinding::Simple(Some(binder)),
                        value: alloc,
                    },
                    span,
                );
                self.local_words.insert(binder, 1);
                for slot in &layout.fields {
                    let load = self.cell_load_repr(
                        raise_cell::PAYLOAD + slot.offset,
                        slot.repr.clone(),
                        span,
                    );
                    self.push_store(binder, slot.offset, load, span);
                }
                self.record_locals.insert(binder, Arc::clone(layout));
            }
        }
    }

    /// Bind an already-lowered value to a fresh temp local (forcing its
    /// evaluation order ahead of whatever follows), tracking its word width.
    pub(super) fn bind_temp(&mut self, value: ExprId, span: Span) -> LocalId {
        let words = self
            .floor_repr(value)
            .map_or(1, |r| r.word_count() as usize);
        let tmp = self.fresh_local();
        self.push_stmt(
            StmtKind::Let {
                binding: LetBinding::Simple(Some(tmp)),
                value,
            },
            span,
        );
        self.local_words.insert(tmp, words);
        tmp
    }

    /// Lower `hid` in a position that **tolerates the absence of a value** — a
    /// statement, a block's tail, a match arm's body. `None` means the
    /// expression produced nothing, which is what `Unit` is in the Floor IR
    /// (a `Unit` fn is `Terminator::Return(None)`; there is no `Unit`
    /// [`ValueRepr`](crate::layout::ValueRepr) to materialize).
    ///
    /// Exactly two forms can be valueless, and both are structural rather than
    /// per-type: a **block with no tail expression**, and a **match whose arms
    /// are all valueless** (which is how an `else`-less `if` — a guard — gets a
    /// branch without a value). Everything else yields a value; routing it here
    /// costs one `Some`.
    ///
    /// Value position calls [`Self::lower_block_value`] instead, which converts
    /// the `None` into an honest `Unsupported`.
    pub(super) fn lower_optional_value(
        &mut self,
        hid: HirExprId,
    ) -> Result<Option<ExprId>, LowerError> {
        let span = self.hir.expr(hid).span;
        match &self.hir.expr(hid).kind {
            hir::ExprKind::Block { stmts, tail } => {
                let (stmts, tail) = (stmts.clone(), *tail);
                self.lower_scope_block(&stmts, tail, span)
            }
            hir::ExprKind::Match { scrutinee, arms } => {
                let (scrutinee, arms) = (*scrutinee, arms.clone());
                self.lower_match(hid, scrutinee, &arms)
            }
            _ => Ok(Some(self.lower_expr(hid)?)),
        }
    }

    /// A nested block in value position (its own LC10 scope: `defer`s run at
    /// its exits, `trap`s merge at its end): its statements append into the
    /// current block, its tail is its value. A valueless nested block has no
    /// value to return — a spanned `Unsupported` keeps the arena total
    /// (codegen rejects a read).
    pub(super) fn lower_block_value(
        &mut self,
        hid: HirExprId,
        stmts: &[hir::Stmt],
        tail: Option<HirExprId>,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        if let Some(value) = self.lower_scope_block(stmts, tail, span)? {
            Ok(value)
        } else {
            let id = self.builder.alloc(ExprKind::Unsupported, span);
            self.record_type(id, hid);
            Ok(id)
        }
    }
}
