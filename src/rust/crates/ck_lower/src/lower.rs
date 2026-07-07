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
//! - **scalar operators** — a `BinaryOp` the type side-table proves integer-
//!   scalar folds to the primitive [`ExprKind::IntOp`] (1:1 with a Cranelift
//!   op). A **String-typed `+` desugars whole** (LC4, `str_lower`): an
//!   arena [`ExprKind::Alloc`] of `len_l + len_r` plus two CFG byte-copy
//!   loops. `String` `==` and every operator in an untyped body (the mock
//!   sliver) stay the transitional [`ExprKind::BinaryOp`].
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
//!   once into a synthetic local, lays a chain of test blocks (`IntOp::Eq`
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
use std::rc::Rc;

use ck_hir::{self as hir, ExprId as HirExprId, LocalId, Symbol};
use ck_span::Span;
use ck_types::{Primitive, Ty, TypeckResults};

use crate::floor_ir::{
    self, BlockId, ConstVal, ExprId, ExprKind, IntBinOp, ListMethod, Stmt, StmtKind,
};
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
    /// The LC6 stamp table: each generic call's callee span → the
    /// monomorphized copy it targets ([`GenericStamps`]).
    generic_stamps: &'a GenericStamps,
    raise_facts: &'a RaiseFacts,
    /// The FS5-Arena alloc-retarget table: armed on the freestanding `fn
    /// main` path, where an arena allocation becomes an ordinary `Call` on
    /// the CkLang `Arena::alloc` ([`ArenaFacts`]).
    arena_facts: ArenaFacts,
    /// The `FS7a` supervisor special-form table: armed on the freestanding
    /// paths whose closure ships the live `Supervisor.ck`, where its three
    /// `= intrinsic` fns desugar at the call site ([`SupervisorFacts`]).
    supervisor_facts: SupervisorFacts,
    /// The FS-test special-form table: armed on the freestanding test path
    /// whose closure ships the live test floor, its six `= intrinsic` fns
    /// desugaring at the call site ([`TestFacts`]).
    test_facts: TestFacts,
    /// The MA1.2 loop-bound facts (the `Bounds::exceeded` target).
    loop_facts: LoopFacts,
    /// The `MA3c-2b` kernel-cycle facts — see [`SchedulerFacts`].
    scheduler_facts: SchedulerFacts,
    /// The `MA3c-2a` actor-state facts: armed on an actor `spawn` / hoisted
    /// `receive` body, where a bare state-field reference lowers to a word
    /// `Load` off the actor's state region and `field with mut value` to the
    /// matching `Store` ([`StateFacts`]).
    state_facts: &'a StateFacts,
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
    record_locals: HashMap<LocalId, Rc<RecordLayout>>,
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
        let kind = match &node.kind {
            hir::ExprKind::Lit(lit) => self.lower_lit(*lit, span)?,
            // Mixed-union forms desugar to frames (LC5, `payload_lower`).
            hir::ExprKind::Ref(res) => return self.lower_ref_expr(hid, *res),
            hir::ExprKind::Call { callee, args } => {
                return self.lower_call_expr(hid, *callee, args);
            }
            // A String-typed `+` desugars whole (LC4, `str_lower`); other
            // operators fold or stay transitional.
            hir::ExprKind::BinaryOp { op, lhs, rhs } => {
                return self.lower_binary_expr(hid, *op, *lhs, *rhs);
            }
            hir::ExprKind::UnaryOp { op, operand } => ExprKind::UnaryOp {
                op: *op,
                operand: self.lower_expr(*operand)?,
            },
            // A nested block in value position flattens into the current
            // block (inside its own LC10 scope: `defer`s run at its exits,
            // `trap`s merge at its end): its statements append here, its
            // tail is its value. A valueless nested block has no value to
            // return — a spanned `Unsupported` keeps the arena total
            // (codegen rejects a read).
            hir::ExprKind::Block { stmts, tail } => {
                match self.lower_scope_block(stmts, *tail, span)? {
                    Some(value) => return Ok(value),
                    None => ExprKind::Unsupported,
                }
            }
            hir::ExprKind::Record { fields, .. } => ExprKind::Record {
                fields: self.lower_field_inits(fields)?,
            },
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
            // The scalar `match` → decision tree (LC2): the desugaring owns
            // its own blocks and returns the merge-param reference directly.
            hir::ExprKind::Match { scrutinee, arms } => {
                return self.lower_match(hid, *scrutinee, arms);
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
            // `with mut` (MA3c-2a, `state_lower`): an armed state-field
            // target stores at the field's offset; anything else is the
            // honest [`LowerError::WithMutTarget`].
            hir::ExprKind::WithMut { target, value } => self.lower_with_mut(hid, *target, *value),
            // `<Actor>::spawn(args)` type-checks but has NO lowering yet.
            hir::ExprKind::Spawn { .. } => Err(LowerError::SpawnUnsupported(span)),
            _ => {
                let id = self.builder.alloc(ExprKind::Unsupported, span);
                self.record_type(id, hid);
                Ok(id)
            }
        }
    }

    /// Dispatch a binary operator: a **String-typed `+`** desugars whole
    /// (LC4, [`Self::lower_string_concat`] — it owns its own blocks and
    /// returns its `StrValue` result); every other operator folds to the
    /// primitive `IntOp` or stays transitional ([`Self::lower_binary`]).
    fn lower_binary_expr(
        &mut self,
        hid: HirExprId,
        op: hir::BinOp,
        lhs: HirExprId,
        rhs: HirExprId,
    ) -> Result<ExprId, LowerError> {
        if op == hir::BinOp::Add && self.is_string_typed(hid) {
            return self.lower_string_concat(hid, lhs, rhs);
        }
        // A mixed-union `==`/`!=` would word-compare frame POINTERS — an
        // honest error until the structural-equality stone (`equals_struct`);
        // an all-bare union's `==` keeps its transitional tag compare.
        if matches!(op, hir::BinOp::Eq | hir::BinOp::Ne) {
            self.reject_payload_value(lhs)?;
            self.reject_payload_value(rhs)?;
        }
        let span = self.hir.expr(hid).span;
        let kind = self.lower_binary(hid, op, lhs, rhs)?;
        let id = self.builder.alloc(kind, span);
        self.record_type(id, hid);
        Ok(id)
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

    /// Fold a literal into its primitive [`ExprKind::Const`] (LC2): an `Int`
    /// parses from source, a `String` decodes its escapes — the value is on
    /// the node, never re-read downstream. A `Float` / `Char` / `Bool`
    /// expression literal is outside the lowered frame (as before LC2).
    fn lower_lit(&self, lit: hir::Lit, span: Span) -> Result<ExprKind, LowerError> {
        match lit {
            hir::Lit::Int => Ok(ExprKind::Const(ConstVal::Int(read_int(self.src, span)?))),
            hir::Lit::Str => Ok(ExprKind::Const(ConstVal::Str(
                read_str(self.src, span)?.into_boxed_str(),
            ))),
            hir::Lit::Float | hir::Lit::Char | hir::Lit::Bool => Ok(ExprKind::Unsupported),
        }
    }

    /// Lower a binary operator: fold to the primitive [`ExprKind::IntOp`] when
    /// the type side-table proves it integer-scalar, else keep the transitional
    /// [`ExprKind::BinaryOp`] (String `==` / any operator in an untyped body —
    /// codegen still dispatches those by operand shape; a **String-typed** `+`
    /// never reaches here — `lower_expr` desugars it, LC4).
    ///
    /// - `-` `*` `!=` `<` `>` `<=` `>=` fold unconditionally: no codegen path
    ///   ever shape-dispatched them, so the primitive form is 1:1.
    /// - `+` folds iff the node's own checked type is `Int` (an *untyped* `+`
    ///   is the mock sliver's concat candidate — the arena walk's honesty).
    /// - `==` folds iff *both operands* check integer-scalar (`Int` / `Bool`):
    ///   a `String` `==` byte-compares, and a variant `==` compares tags via
    ///   the transitional operand-shape path.
    /// - `/` `%` `and` `or` never fold (no primitive yet) — the transitional
    ///   node is rejected by codegen exactly as before.
    fn lower_binary(
        &mut self,
        hid: HirExprId,
        op: hir::BinOp,
        lhs: HirExprId,
        rhs: HirExprId,
    ) -> Result<ExprKind, LowerError> {
        let folded = match op {
            hir::BinOp::Sub => Some(IntBinOp::Sub),
            hir::BinOp::Mul => Some(IntBinOp::Mul),
            hir::BinOp::Ne => Some(IntBinOp::Ne),
            hir::BinOp::Lt => Some(IntBinOp::Lt),
            hir::BinOp::Gt => Some(IntBinOp::Gt),
            hir::BinOp::Le => Some(IntBinOp::Le),
            hir::BinOp::Ge => Some(IntBinOp::Ge),
            hir::BinOp::Add if self.is_int_typed(hid) => Some(IntBinOp::Add),
            hir::BinOp::Eq if self.is_scalar_typed(lhs) && self.is_scalar_typed(rhs) => {
                Some(IntBinOp::Eq)
            }
            _ => None,
        };
        let (a, b) = (self.lower_expr(lhs)?, self.lower_expr(rhs)?);
        Ok(match folded {
            Some(op) => ExprKind::IntOp { op, a, b },
            None => ExprKind::BinaryOp { op, lhs: a, rhs: b },
        })
    }

    /// Whether the checker recorded an `Int` type for `hid`.
    fn is_int_typed(&self, hid: HirExprId) -> bool {
        matches!(
            self.types.types.get(&hid),
            Some(Ty::Primitive(Primitive::Int | Primitive::I64))
        )
    }

    /// Whether the checker recorded a `String` type for `hid` — the LC4
    /// concat-desugar trigger (synthesis-only: the side-table decides, never
    /// an operand-shape guess; the untyped mock sliver stays transitional).
    fn is_string_typed(&self, hid: HirExprId) -> bool {
        matches!(
            self.types.types.get(&hid),
            Some(Ty::String | Ty::EmptyString)
        )
    }

    /// Whether the checker recorded a one-word integer-scalar type (`Int` /
    /// `Bool`) for `hid` — the operand shapes an `==` folds to a plain `icmp`
    /// over.
    fn is_scalar_typed(&self, hid: HirExprId) -> bool {
        matches!(
            self.types.types.get(&hid),
            Some(Ty::Primitive(
                Primitive::Int | Primitive::I64 | Primitive::Bool
            ))
        )
    }

    /// Lower method-call sugar (E4): classify the method name into a
    /// [`ListMethod`]; a `send` is the `MA2c` honest error (it type-checked,
    /// but message delivery is MA3's slice — an explicit spanned
    /// [`LowerError::SendUnsupported`], never a silently-dropped statement);
    /// any other unrecognized method stays out of frame. `send` is recognized
    /// by its source spelling at the method-name span — source-faithful, so
    /// no driver has to thread an interned symbol for a method that never
    /// lowers.
    fn lower_method_call(
        &mut self,
        receiver: HirExprId,
        method: Symbol,
        method_span: Span,
        args: &[HirExprId],
    ) -> Result<ExprKind, LowerError> {
        if self.span_text(method_span) == "send" {
            return Err(LowerError::SendUnsupported(method_span));
        }
        match self.classify_method(method) {
            Some(list_method) => Ok(ExprKind::ListMutate {
                receiver: self.lower_expr(receiver)?,
                method: list_method,
                args: self.lower_all(args)?,
            }),
            None => Ok(ExprKind::Unsupported),
        }
    }

    /// The source text under `span` — the method-name reader for
    /// [`Self::lower_method_call`]. Out-of-range spans (a synthesized node)
    /// read as empty.
    fn span_text(&self, span: Span) -> &str {
        self.src
            .get(span.start.to_usize()..span.end.to_usize())
            .unwrap_or("")
    }

    /// Classify a method-call name into a [`ListMethod`], or `None` if it is
    /// neither `append` nor `clear`.
    fn classify_method(&self, method: Symbol) -> Option<ListMethod> {
        if Some(method) == self.methods.append {
            Some(ListMethod::Append)
        } else if Some(method) == self.methods.clear {
            Some(ListMethod::Clear)
        } else {
            None
        }
    }

    /// Lower one HIR block statement into the current Floor block. A `let`
    /// dispatches by pattern shape (`record_lower::lower_let_stmt` — the LC3
    /// record desugarings live there); `defer` / `trap` register with the
    /// enclosing raise scope (LC10, `raise_lower`); the explicit `return`
    /// stays a spanned [`StmtKind::Unsupported`], which codegen rejects.
    fn lower_stmt(&mut self, stmt: &hir::Stmt) -> Result<(), LowerError> {
        let kind = match &stmt.kind {
            hir::StmtKind::Let { pattern, value } => {
                // A `let` whose initializer is a sanctioned may-raise call
                // gets its post-call check after the bind (LC10).
                let checked = self.is_may_raise_call(*value);
                if checked {
                    self.checked_call_ok = Some(*value);
                }
                self.lower_let_stmt(pattern, *value, stmt.span)?;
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
mod entry;
mod error;
mod facts;
mod list_lower;
mod literals;
mod loop_facts;
mod loop_lower;
mod match_lower;
mod payload_lower;
mod raise_facts;
mod raise_lower;
mod raise_prop;
mod record_lower;
mod scheduler_facts;
mod scheduler_lower;
mod stamps;
mod state_facts;
mod state_lower;
mod str_lower;
mod supervisor_facts;
mod supervisor_lower;
mod synthetic;
mod test_facts;
mod test_lower;

pub use arena_facts::ArenaFacts;
pub use entry::{lower_body, lower_body_full, lower_body_with};
pub use error::LowerError;
pub use facts::{PayloadSlot, VariantFacts, VariantLayout};
use literals::{read_int, read_str};
pub use loop_facts::LoopFacts;
pub use raise_facts::{ErrTypeFacts, ErrValueShape, RaiseFacts};
pub use scheduler_facts::SchedulerFacts;
pub use stamps::GenericStamps;
pub use state_facts::{StateFacts, StateRegion};
pub use supervisor_facts::{SupervisorFacts, SupervisorForm};
pub use test_facts::{TestFacts, TestForm};
