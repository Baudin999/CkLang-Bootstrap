//! The `HIR → Floor IR` pass — LC2's desugaring walk: a per-function pass that
//! flattens the HIR's structured tree into the Floor IR's block-based body and
//! lowers the **scalar subset** through the primitive tier.
//!
//! What the pass now decides (retired from codegen):
//!
//! - **literal folding** — an `Int` literal is parsed from source into a
//!   [`ConstVal::Int`]; a `String` literal's escapes are decoded here into
//!   [`ConstVal::Str`] (the `(ptr, len)` materialization *decision*; codegen
//!   only defines the bytes).
//! - **scalar operators** — since operators-B2 every operator is content-driven
//!   `MethodCall` sugar: T-1b (`method_impls`) rewrites the driver-resolved
//!   call to a direct, data-last [`ExprKind::Call`] on its coherence-settled
//!   impl method. When that callee bottoms out at a floor-intrinsic leaf
//!   (`Floor::iadd`/`fadd`/…), codegen's intrinsic-target table — not this
//!   pass — folds the call to the single Cranelift op; this pass never
//!   constructs [`ExprKind::ScalarOp`] from user arithmetic (only
//!   pass-synthesized vocabulary — loop counters, watermark/tag increments —
//!   still allocates one directly, see `loop_lower` / `raise_prop` /
//!   `scheduler_lower`). A **String-typed `+` desugars whole** (LC4,
//!   `str_lower`): an arena [`ExprKind::Alloc`] of `len_l + len_r` plus two
//!   CFG byte-copy loops. Every operator in a mock body rewrites through the
//!   same T-1b table (mock-op bodies are typed since the operators-B2
//!   finishing pass); there is no untyped/transitional operator path left.
//! - **lists + index-reads** (LC4, `list_lower`) — a list literal in a
//!   block-rooted body becomes an arena `Alloc` + strided `Store`s; an
//!   index-read off it an `Offset` + `Load`; a field projection off an
//!   indexed record element a `Load` at the field's planned offset. The one
//!   transitional exception is a mock `state { }` field initializer's
//!   bare-root list, which codegen's region init consumes whole.
//! - **block flattening** — nested HIR `Block`s dissolve into the current
//!   Floor block's statement list; the body's tail becomes the
//!   [`Terminator::Return`] operand.
//! - **scalar `match` → a decision tree** — the pass evaluates the scrutinee
//!   once into a synthetic local, lays a chain of test blocks (`ScalarOp::Eq`
//!   compare + [`Terminator::Branch`]), gives `when` guards their fall-through
//!   blocks (guard-false → the next arm's test, never the merge), and merges
//!   every arm's value through a **merge-block parameter**. An exhaustive
//!   no-catch-all chain terminates its impossible fallthrough with
//!   [`Terminator::Trap`]. Variant arms resolve through the driver-threaded
//!   [`VariantFacts`] table (`ck_lower ↛ ck_resolve`: the driver resolves each
//!   arm head off the CST and hands the facts down): a bare arm of an all-bare
//!   union compares the immediate P2.3 tag word; a mixed-union arm loads the
//!   tag off the scrutinee's tagged-record frame and binds each payload
//!   subpattern with a `Load` at its slot (LC5, `match_lower`).
//! - **payload-variant construction** (LC5, `payload_lower`) — a mixed-union
//!   value is a tagged record: `FrameAlloc(union size)` + `Store` tag +
//!   per-payload `Store`s; the per-union repr rule and the layouts come from
//!   the same [`VariantFacts`] table.
//!
//! A `match` the pass cannot desugar — a list / type-assert / nested-payload
//! pattern, or a mixed union whose layout the driver marked inexpressible —
//! is an honest [`LowerError`]: with the high-level `Match` node gone there is
//! nothing half-lowered to hide behind.
//!
//! Two invariants carry through every desugaring: the **projection** (every
//! synthesized node inherits the source span it desugared from) and the **type
//! side-table** (each 1:1-lowered node keeps its checked type; synthesized
//! nodes derive one where it is defined — a compare is `Bool`, a scrutinee
//! reference is the scrutinee's type).

use std::collections::HashMap;
use std::sync::Arc;

use ck_hir::{self as hir, ExprId as HirExprId, LocalId, Symbol};
use ck_span::Span;
use ck_types::{Ty, TypeckResults};

use crate::floor_ir::{self, BlockId, ConstVal, ExprId, ExprKind, Stmt, StmtKind};
use crate::layout::RecordLayout;

/// The interned names of the mock-state list-mutation methods (slice E4), so
/// the pass can classify a [`hir::ExprKind::MethodCall`] into a [`ListMethod`]
/// without an interner. The driver interns them once and threads them into
/// [`lower_body_with`]; a body with no method call lowers with the
/// [`default`](ListMethods::default) empty set.
#[derive(Clone, Copy, Default)]
pub struct ListMethods {
    /// The interned `append` method name, if the driver registered it.
    pub append: Option<Symbol>,
    /// The interned `clear` method name, if the driver registered it.
    pub clear: Option<Symbol>,
}

/// Per-body lowering state: the source HIR body being walked, its recorded
/// types, its source text, the driver-settled inputs, the Floor IR builder
/// being filled, the **current block** statements append to (a `match` splits
/// it), and the next synthetic [`LocalId`] (allocated above every id the HIR
/// body uses, so a scrutinee temp / merge param never collides with a real
/// binder).
struct Lowering<'a> {
    hir: &'a hir::Body,
    types: &'a TypeckResults,
    src: &'a str,
    methods: ListMethods,
    local_names: &'a [Symbol],
    variant_facts: &'a VariantFacts,
    /// The FC-a record value-type ABI table: every record `TypeId`'s flattened
    /// crossing layout, so a record-typed **parameter** (and a record-returning
    /// call's `let` binding) is registered in [`Self::record_locals`] and its
    /// projections lower to offset `Load`s — the callee reads a param's fields
    /// exactly as a `let`-bound record's. Keyed by `TypeId`, never by name.
    record_layouts: &'a crate::layout::RecordLayouts,
    /// The LC6 stamp table: each generic call's callee span → the
    /// monomorphized copy it targets ([`GenericStamps`]).
    generic_stamps: &'a GenericStamps,
    /// The T-1b impl-method dispatch table: each resolved `MethodCall`'s
    /// method-name span → the impl method [`FnId`] the operand types selected
    /// ([`MethodImpls`]). A hit rewrites the call to a direct data-last `Call`.
    method_impls: &'a MethodImpls,
    /// The driver-settled module-const table ([`ConstFacts`]): a `Ref` to a
    /// module `const` folds to its compile-time [`ConstVal`] — the immediate
    /// its literal would be (Law 1) — or refuses with the honest
    /// [`LowerError::ConstUnfoldable`] when the driver could not fold it.
    const_facts: &'a ConstFacts,
    raise_facts: &'a RaiseFacts,
    /// [`TrailFacts::capacity`] — sizes the raise cell, bounds every append.
    trail_capacity: u32,
    /// [`TrailFacts::fn_site`], resolved: every trail frame's first half.
    fn_site: ck_span::Span,
    /// The FS5-Arena alloc-retarget table: armed on the freestanding `fn
    /// main` path, where an arena allocation becomes an ordinary `Call` on
    /// the CkLang `Arena::alloc` ([`ArenaFacts`]).
    arena_facts: ArenaFacts,
    /// The MA1.2 loop-bound facts (the `Bounds::exceeded` target).
    loop_facts: LoopFacts,
    /// The product of the enclosing loops' declared bounds — the worst-case
    /// run count of an arena-allocation site emitted here (MA1.2, plan.md
    /// §4's loop-sizing rule). `1` outside any loop; `arena_alloc_local`
    /// records it on every arena-allocation node.
    loop_factor: u64,
    builder: floor_ir::BodyBuilder,
    current: BlockId,
    next_synthetic: u32,
    /// The known word width of each `let`-bound local, tracked as the walk
    /// proceeds — the shape-law input for planning a record layout whose field
    /// value is a local reference (LC3, [`crate::layout`]).
    local_words: HashMap<LocalId, usize>,
    /// The planned frame layout of each local bound to a record base pointer
    /// (LC3) — what makes `p.x`, `p with { … }`, and `let R { … } = p` lower
    /// to offset `Load`s/`Store`s off `p`'s frame.
    record_locals: HashMap<LocalId, Arc<RecordLayout>>,
    /// The subset of [`Self::record_locals`] bound by a **`let mut` record**
    /// binder (or the actor-`state` desugar's synthesized state record): a
    /// record value mutated **in place**. A field read is the ordinary record
    /// projection `Load`; a `record.field with mut e` / `record with mut { … }`
    /// stores over the field's slot(s) in the same frame — no copy, the record
    /// value law extended from scalar `with mut` to a frame. There is ZERO
    /// difference between `let x: Int = 1` + `x with mut …` and a `let mut`
    /// record field's in-place store (owner, 2026-07-21: the actor `state`
    /// block IS a `let mut state: State` record).
    mut_records: std::collections::HashSet<LocalId>,
    /// The region-seat facts for the §2a-generated `impl Actor<T>` bodies
    /// (`lower::seats`): a seated record literal lowers over the acquired
    /// region base instead of a fresh frame, and a marked release call frees
    /// the receiver's base. Empty for every ordinary body.
    seats: &'a SeatFacts,
    /// The register law's `let mut` bookkeeping (owner ruling, 2026-07-18
    /// "option b"): each in-scope mutable local's current value as a synthetic
    /// backing local, plus the lexical scope stack. A read is a `Ref` (no
    /// `Load`), a `with mut` an SSA rebind (no `Store`), and every in-scope
    /// mutable local threads through loop heads / match merges as a block param
    /// — never a memory slot (`mut_lower`).
    mut_locals: mut_lower::MutLocals,
    /// The element shape of each local bound to a list-literal buffer (LC4) —
    /// the list twin of [`Self::record_locals`], so `xs[i]` off a `let`-bound
    /// list local desugars to the same `Offset` + `Load` as an index off the
    /// literal itself, reading the element stride/repr this local recorded.
    list_locals: HashMap<LocalId, list_lower::ListShape>,
    /// The body's root when it is a bare (non-`Block`) expression — a mock
    /// `state { }` field initializer, whose root list literal stays the
    /// transitional [`ExprKind::List`] (LC4's one list-desugar exception).
    bare_root: Option<HirExprId>,
    /// The LC10 scope stack — one frame per lexical block, holding its
    /// registered `defer`s and installed `trap`s (`raise_lower`).
    scopes: Vec<raise_facts::RaiseScope>,
    /// The one HIR call the enclosing statement/tail hook sanctioned for a
    /// post-call raise check — `lower_call_expr` rejects a may-raise call
    /// anywhere else (an operand position has no place to put the check).
    checked_call_ok: Option<HirExprId>,
    /// The body root's checked type — shapes the propagation path's dummy
    /// return so every entry wrapper's `ReturnMode` accepts it.
    body_ty: Option<Ty>,
}

impl Lowering<'_> {
    /// Lower one HIR expression node, returning the [`ExprId`] of the Floor IR
    /// node holding its value. Straight-line children allocate arena nodes; a
    /// `match` splits the current block and returns a reference to its merge
    /// block's parameter.
    fn lower_expr(&mut self, hid: HirExprId) -> Result<ExprId, LowerError> {
        let node = self.hir.expr(hid);
        let span = node.span;
        if let Some(id) = self.settled_seat(hid, span) {
            return Ok(id);
        }
        let kind = match &node.kind {
            hir::ExprKind::Lit(lit) => return self.lower_lit(hid, *lit, span),
            // Mixed-union forms desugar to frames (LC5, `payload_lower`).
            hir::ExprKind::Ref(res) => return self.lower_ref_expr(hid, *res),
            hir::ExprKind::Call { callee, args } => {
                return self.lower_call_expr(hid, *callee, args);
            }
            // Value-logical `&&` / `||` (`plan_operators.md` §4) short-circuit
            // through the generic `Branch` + merge CFG (`short_circuit`); every
            // other operator is a `MethodCall` now, no node of its own here.
            &hir::ExprKind::ShortCircuit {
                then_is_rhs,
                lhs,
                rhs,
            } => return self.lower_short_circuit(hid, then_is_rhs, lhs, rhs),
            // A nested block in value position flattens into the current
            // block ([`Self::lower_block_value`] — its own LC10 scope).
            hir::ExprKind::Block { stmts, tail } => {
                return self.lower_block_value(hid, stmts, *tail, span);
            }
            hir::ExprKind::Record { fields, .. } => ExprKind::Record {
                fields: self.lower_field_inits(fields)?,
            },
            // A `(| … |)` tuple is an unnamed record over its components (§2a).
            hir::ExprKind::Tuple { components } => return self.lower_tuple(hid, components),
            // A projection off a frame record desugars to a `Load` at the
            // field's planned offset (LC3); only the mock-region receivers
            // stay the transitional node. Lives in `record_lower`.
            hir::ExprKind::FieldAccess {
                receiver,
                field_name,
            } => return self.lower_field_access(hid, *receiver, *field_name),
            // The `with`-update override form desugars to a frame copy plus
            // per-override `Store`s (LC3); the projection forms stay a spanned
            // `Unsupported` (codegen rejects them honestly, as before).
            hir::ExprKind::With { .. } => return self.lower_with_value(hid),
            // Lists + index-reads desugar in `list_lower` (LC4); only the
            // mock residue keeps the transitional nodes.
            hir::ExprKind::List { .. } => return self.lower_list_expr(hid),
            hir::ExprKind::Index { receiver, index } => {
                return self.lower_index(hid, *receiver, *index);
            }
            hir::ExprKind::MethodCall {
                receiver,
                method,
                method_span,
                args,
            } => self.lower_method_call(*receiver, *method, *method_span, args)?,
            // The scalar `match` → decision tree (LC2): the desugaring owns its
            // own blocks and returns the merge-param reference directly.
            hir::ExprKind::Match { scrutinee, arms } => {
                return self.lower_match_value(hid, *scrutinee, arms, span);
            }
            // MA1.2 loops (`loop_lower`), the `for` honest error (MA1.2b),
            // or the spanned out-of-frame placeholder — all in the fallback.
            other => return self.lower_fallback(hid, other, span),
        };
        let id = self.builder.alloc(kind, span);
        self.record_type(id, hid);
        Ok(id)
    }

    /// Lower every expression in `ids`, in order.
    pub(super) fn lower_all(&mut self, ids: &[HirExprId]) -> Result<Vec<ExprId>, LowerError> {
        ids.iter().map(|&a| self.lower_expr(a)).collect()
    }
}

impl Lowering<'_> {
    /// The `lower_expr` fallback arm: `while<N>` desugars (MA1.2a,
    /// `loop_lower`); a `for` (+ its range iterable) has a full FRONT-END
    /// (MA1.1) but NO lowering until MA1.2b — a real spanned
    /// [`LowerError::LoopUnsupported`], never a silently-dropped statement
    /// (a loop in statement position would otherwise vanish through an
    /// unread `Unsupported` node); every other out-of-frame form keeps the
    /// transitional spanned placeholder a later slice replaces.
    fn lower_fallback(
        &mut self,
        hid: HirExprId,
        kind: &hir::ExprKind,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        match kind {
            &hir::ExprKind::While {
                bound,
                condition,
                body,
            } => self.lower_while_loop(hid, bound, condition, body),
            // MA1.2b: `for` over a literal-endpoint range / a list literal.
            hir::ExprKind::For {
                pattern,
                iterable,
                body,
            } => self.lower_for_loop(hid, pattern, *iterable, *body),
            // A range only ever lowers THROUGH its `for` (the front-end's
            // E0735 rejects any other position); reaching here bare is
            // defensive.
            hir::ExprKind::Range { .. } => Err(LowerError::LoopUnsupported(span)),
            // The general postfix coercion `value::Type` (§1b) rides the ONE
            // `coerce` entry (`convert_lower`) — see [`Self::lower_coerce`].
            &hir::ExprKind::Coerce { value } => self.lower_coerce(hid, value),
            // `with mut` (`mut_lower`): a `let mut` local rebinds by the
            // register law; anything else is the honest
            // [`LowerError::WithMutTarget`].
            hir::ExprKind::WithMut { target, value } => self.lower_with_mut(hid, *target, *value),
            _ => {
                let id = self.builder.alloc(ExprKind::Unsupported, span);
                self.record_type(id, hid);
                Ok(id)
            }
        }
    }

    /// Lower a **transitional** record literal's field initializers, in source
    /// order (a list element / mock-append argument — the record-like
    /// positions desugar in `record_lower` instead).
    fn lower_field_inits(
        &mut self,
        fields: &[hir::FieldInit],
    ) -> Result<Vec<floor_ir::FieldInit>, LowerError> {
        fields
            .iter()
            .map(|f| {
                Ok(floor_ir::FieldInit {
                    name: f.name,
                    value: self.lower_expr(f.value)?,
                })
            })
            .collect()
    }

    /// Lower a `(| … |)` tuple literal to the SAME transitional
    /// [`ExprKind::Record`] frame a headed record literal lowers to (the tuple
    /// discipline, `plan_values_02.md` §2a: a tuple is an unnamed record over
    /// its ordered components). The recorded `Ty::Tuple` classifies the frame's
    /// crossing shape (`layout::value_repr_of_ty`), so the tuple crosses a `fn`
    /// boundary by the same FC-a word-list law a record does.
    fn lower_tuple(
        &mut self,
        hid: HirExprId,
        components: &[HirExprId],
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let fields = self.lower_tuple_components(components)?;
        let id = self.builder.alloc(ExprKind::Record { fields }, span);
        self.record_type(id, hid);
        Ok(id)
    }

    /// Lower a tuple literal's ordered component values into transitional
    /// [`floor_ir::FieldInit`]s, in source order. A tuple has no field names
    /// (identity is positional — the tuple discipline), so every slot carries
    /// the never-read placeholder name `Symbol(0)`, matching the positional
    /// layout the frame law plans from these same component shapes
    /// (`layout::plan_tuple` / the `union_frame` convention). The positions are
    /// what carry meaning: slot `k` is component `k`.
    fn lower_tuple_components(
        &mut self,
        components: &[HirExprId],
    ) -> Result<Vec<floor_ir::FieldInit>, LowerError> {
        components
            .iter()
            .map(|&c| {
                Ok(floor_ir::FieldInit {
                    name: Symbol(0),
                    value: self.lower_expr(c)?,
                })
            })
            .collect()
    }

    /// Fold a literal into its primitive [`ExprKind::Const`] (LC2) at its
    /// **intrinsic** width — the literal self-types (`plan_values_02.md`
    /// §1.1), so an `Int` is always the default int word and a `Float` the
    /// default float word; a `Char` decodes to its code point at its leaf's
    /// 32-bit unsigned repr, a `Bool` to its `0`/`1` truth word at its leaf's
    /// 8-bit unsigned repr, a `String` decodes its escapes. When the checker
    /// typed the node at a *different* leaf — the coercion turbofish
    /// `21::<u8>` — the const rides the ONE [`Lowering::coerce`] entry
    /// (`convert_lower`); Cranelift constant-folds the wrap, so the emitted
    /// code is still a single `iconst` at the target width.
    fn lower_lit(
        &mut self,
        hid: HirExprId,
        lit: hir::Lit,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let (kind, intrinsic) = match lit {
            hir::Lit::Int => (
                ExprKind::Const(ConstVal::Int {
                    bits: read_int(self.src, span)?,
                    ty: ck_hir::LeafRepr::word_int(),
                }),
                Some(ck_hir::LeafRepr::word_int()),
            ),
            hir::Lit::Float => (
                ExprKind::Const(ConstVal::Float {
                    bits: read_float(self.src, span)?,
                    ty: ck_hir::LeafRepr::word_float(),
                }),
                Some(ck_hir::LeafRepr::word_float()),
            ),
            hir::Lit::Str => (
                ExprKind::Const(ConstVal::Str(read_str(self.src, span)?.into_boxed_str())),
                None,
            ),
            // A pattern literal materializes as its raw string value (a
            // `Pattern` is a `newtype` over `String<256>`, `plan_literals` §3) —
            // the same `(ptr, len)` string decision as `Str`, reading the
            // opaque span between the backticks. The DSL inside stays opaque to
            // lowering (slice 8's engine interprets it).
            hir::Lit::Pattern => (
                ExprKind::Const(ConstVal::Str(
                    read_pattern(self.src, span)?.into_boxed_str(),
                )),
                None,
            ),
            hir::Lit::Char => (
                ExprKind::Const(ConstVal::Int {
                    bits: read_char(self.src, span)?,
                    ty: self
                        .leaf_ty_of(hid)
                        .unwrap_or(ck_hir::LeafRepr::unsigned_word(32)),
                }),
                None,
            ),
            hir::Lit::Bool => (
                ExprKind::Const(ConstVal::Int {
                    bits: read_bool(self.src, span)?,
                    ty: self
                        .leaf_ty_of(hid)
                        .unwrap_or(ck_hir::LeafRepr::unsigned_word(8)),
                }),
                None,
            ),
            // An exotic literal (`2026-07-20`) carries its `from_literal`-folded
            // representation word (slice 8d-i·b); it lowers by [`Self::typed_lit_const`].
            hir::Lit::Typed(_tid, bits) => (self.typed_lit_const(hid, bits), None),
        };
        let id = self.builder.alloc(kind, span);
        self.record_type(id, hid);
        Ok(match intrinsic {
            Some(from) => {
                let to = self.types.types.get(&hid).cloned();
                self.coerce(id, Some(from), to, span)
            }
            None => id,
        })
    }

    /// Lower a reference to a module `const` (T4): the driver-folded
    /// [`ConstVal`] becomes the same immediate node its literal would be,
    /// riding the ONE `coerce` entry exactly as [`Self::lower_lit`]'s `Int`
    /// arm does (so `X::u8` narrows by the same law as `42::u8`). A const the
    /// driver could not fold is the honest spanned
    /// [`LowerError::ConstUnfoldable`] — never a guessed value.
    pub(super) fn lower_const_ref(
        &mut self,
        hid: HirExprId,
        cid: ck_hir::ConstId,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let Some(val) = self.const_facts.get(cid) else {
            return Err(LowerError::ConstUnfoldable(span));
        };
        let (kind, intrinsic) = match val {
            ConstVal::Int { bits, ty } => (
                ExprKind::Const(ConstVal::Int {
                    bits: *bits,
                    ty: *ty,
                }),
                Some(*ty),
            ),
            other => (ExprKind::Const(other.clone()), None),
        };
        let id = self.builder.alloc(kind, span);
        self.record_type(id, hid);
        Ok(match intrinsic {
            Some(from) => {
                let to = self.types.types.get(&hid).cloned();
                self.coerce(id, Some(from), to, span)
            }
            None => id,
        })
    }

    /// Lower one HIR block statement into the current Floor block. A `let`
    /// dispatches by pattern shape (`record_lower::lower_let_stmt` — the LC3
    /// record desugarings live there); `defer` / `trap` register with the
    /// enclosing raise scope (LC10, `raise_lower`); the explicit `return`
    /// stays a spanned [`StmtKind::Unsupported`], which codegen rejects.
    fn lower_stmt(&mut self, stmt: &hir::Stmt) -> Result<(), LowerError> {
        let kind = match &stmt.kind {
            hir::StmtKind::Let {
                pattern,
                value,
                mutable,
            } => {
                // A `let` whose initializer is a sanctioned may-raise call
                // gets its post-call check after the bind (LC10).
                let checked = self.is_may_raise_call(*value);
                if checked {
                    self.checked_call_ok = Some(*value);
                }
                self.lower_let_dispatch(pattern, *value, *mutable, stmt.span)?;
                if checked {
                    self.emit_post_call_check(stmt.span)?;
                }
                return Ok(());
            }
            hir::StmtKind::Expr(e) => return self.lower_expr_stmt(*e, stmt.span),
            hir::StmtKind::Defer(e) => {
                self.register_defer(*e, stmt.span);
                return Ok(());
            }
            hir::StmtKind::Trap { binder, body } => {
                return self.register_trap(*binder, *body, stmt.span);
            }
            hir::StmtKind::Return(_) => StmtKind::Unsupported,
        };
        self.push_stmt(kind, stmt.span);
        Ok(())
    }

    /// Append a statement to the current block.
    fn push_stmt(&mut self, kind: StmtKind, span: Span) {
        let block = self.current;
        self.builder.push_stmt(block, Stmt { kind, span });
    }

    /// Copy the computed type the checker recorded for the HIR node `hid` onto
    /// the freshly-allocated Floor IR node `id`.
    fn record_type(&mut self, id: ExprId, hid: HirExprId) {
        if let Some(ty) = self.types.types.get(&hid) {
            self.builder.record_type(id, ty.clone());
        }
    }

    /// Allocate a fresh synthetic [`LocalId`], above every id the HIR body
    /// uses (see [`synthetic_base`]).
    fn fresh_local(&mut self) -> LocalId {
        let l = LocalId(self.next_synthetic);
        self.next_synthetic += 1;
        l
    }
}

mod alloc_lower;
mod arena_facts;
mod const_facts;
mod convert_lower;
mod entry;
mod error;
mod facts;
mod list_lower;
mod literals;
mod loop_facts;
mod loop_lower;
mod match_lower;
mod match_test;
mod method_impls;
mod mut_lower;
mod newtype_lower;
mod payload_lower;
mod raise_facts;
mod raise_lower;
mod raise_prop;
mod record_lower;
mod record_seed;
mod record_shape;
mod seats;
mod short_circuit;
mod stamps;
mod state_lower;
mod synthetic;

pub use arena_facts::ArenaFacts;
pub use const_facts::ConstFacts;
pub use entry::{lower_body, lower_body_full, lower_body_with};
pub use error::LowerError;
pub use facts::{PayloadSlot, VariantFacts, VariantLayout};
use literals::{read_bool, read_char, read_float, read_int, read_pattern, read_str};
pub use loop_facts::LoopFacts;
pub use method_impls::MethodImpls;

/// Parse an `Int` literal's source text by the ONE integer reader (LC2's
/// fold-once discipline) — exported for the driver's const fold, so a
/// `const` initializer's literal parses by exactly the law a body literal
/// does.
///
/// # Errors
/// [`LowerError::IntLiteral`] when the span's text is not a base-10 integer.
pub fn read_int_literal(src: &str, span: Span) -> Result<i64, LowerError> {
    literals::read_int(src, span)
}

/// The `Bool` twin of [`read_int_literal`] — the one boolean reader,
/// returning the `0`/`1` word.
///
/// # Errors
/// [`LowerError::BoolLiteral`] when the text is neither `true` nor `false`.
pub fn read_bool_literal(src: &str, span: Span) -> Result<i64, LowerError> {
    literals::read_bool(src, span)
}
pub use raise_facts::{ErrTypeFacts, ErrValueShape, RaiseFacts, TrailFacts};
pub use seats::{PlexField, SeatFacts};
pub use stamps::GenericStamps;
