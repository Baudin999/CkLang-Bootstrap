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
    self, BlockId, ConstVal, ExprId, ExprKind, IntBinOp, ListMethod, Stmt, StmtKind, Terminator,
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

/// Lower one typed HIR body into a [`floor_ir::Body`]. A per-function pass: no
/// global state, no cross-function dependency, so bodies lower in parallel.
///
/// `types` supplies the per-`ExprId` computed types the checker recorded for
/// `hir`; `src` is the body's source text (literal values fold here — LC2).
/// The [`ListMethods`] / binder-name / variant-fact inputs are empty; a body
/// that needs them uses [`lower_body_with`].
///
/// # Errors
/// A [`LowerError`] for a construct the pass cannot desugar (see the enum).
pub fn lower_body(
    hir: &hir::Body,
    types: &TypeckResults,
    src: &str,
) -> Result<floor_ir::Body, LowerError> {
    lower_body_with(
        hir,
        types,
        src,
        ListMethods::default(),
        &[],
        &VariantFacts::default(),
        &GenericStamps::default(),
    )
}

/// Lower one typed HIR body with the full driver-settled inputs: the interned
/// mock-mutation method names (`methods`, E4), the per-[`LocalId`] binder
/// names (`local_names`, R2c record destructures — `ck_lower` holds no
/// interner), the variant fact table (`variant_facts`, R2d/LC5 — arm
/// tags, the per-union mixed repr rule, and the tagged-record layouts), and
/// the monomorphization stamp table (`generic_stamps`, LC6 — each generic
/// call's callee retargeted to its driver-minted specialized copy). Every
/// other behaviour matches [`lower_body`].
///
/// # Errors
/// A [`LowerError`] for a construct the pass cannot desugar (see the enum).
pub fn lower_body_with(
    hir: &hir::Body,
    types: &TypeckResults,
    src: &str,
    methods: ListMethods,
    local_names: &[Symbol],
    variant_facts: &VariantFacts,
    generic_stamps: &GenericStamps,
) -> Result<floor_ir::Body, LowerError> {
    let root = hir.root();
    let root_node = hir.expr(root);
    let root_span = root_node.span;
    // A body whose root is a bare (non-`Block`) expression is a mock
    // `state { }` field initializer — the one surface whose list literal stays
    // the transitional node (codegen's region init consumes it whole, LC4).
    let bare_root = (!matches!(root_node.kind, hir::ExprKind::Block { .. })).then_some(root);
    let mut cx = Lowering {
        hir,
        types,
        src,
        methods,
        local_names,
        variant_facts,
        generic_stamps,
        builder: floor_ir::BodyBuilder::new(root_span),
        current: BlockId(0),
        next_synthetic: synthetic_base(hir, local_names),
        local_words: HashMap::new(),
        record_locals: HashMap::new(),
        bare_root,
    };
    // The resolver's invariant makes a fn body's root a `Block`; a mock
    // `state { }` field initializer's root is its bare value expression. Both
    // flatten to `Return`-terminated straight-line code unless a `match`
    // splits the flow.
    let tail = match &hir.expr(root).kind {
        hir::ExprKind::Block { stmts, tail } => {
            for stmt in stmts {
                cx.lower_stmt(stmt)?;
            }
            tail.map(|t| cx.lower_expr(t)).transpose()?
        }
        _ => Some(cx.lower_expr(root)?),
    };
    let end = cx.current;
    cx.builder.terminate(end, Terminator::Return(tail));
    Ok(cx.builder.finish())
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
            // block: its statements append here, its tail is its value. A
            // valueless nested block has no value to return — a spanned
            // `Unsupported` keeps the arena total (codegen rejects a read).
            hir::ExprKind::Block { stmts, tail } => {
                for stmt in stmts {
                    self.lower_stmt(stmt)?;
                }
                match tail {
                    Some(t) => return self.lower_expr(*t),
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
                args,
                ..
            } => self.lower_method_call(*receiver, *method, args)?,
            // The scalar `match` → decision tree (LC2): the desugaring owns
            // its own blocks and returns the merge-param reference directly.
            hir::ExprKind::Match { scrutinee, arms } => {
                return self.lower_match(hid, *scrutinee, arms);
            }
            // Out of the LC2 frame — a single spanned placeholder; the
            // desugaring lands in a later slice.
            _ => ExprKind::Unsupported,
        };
        let id = self.builder.alloc(kind, span);
        self.record_type(id, hid);
        Ok(id)
    }

    /// Lower every expression in `ids`, in order.
    pub(super) fn lower_all(&mut self, ids: &[HirExprId]) -> Result<Vec<ExprId>, LowerError> {
        ids.iter().map(|&a| self.lower_expr(a)).collect()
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
    /// [`ListMethod`]; an unrecognized method is out of frame.
    fn lower_method_call(
        &mut self,
        receiver: HirExprId,
        method: Symbol,
        args: &[HirExprId],
    ) -> Result<ExprKind, LowerError> {
        match self.classify_method(method) {
            Some(list_method) => Ok(ExprKind::ListMutate {
                receiver: self.lower_expr(receiver)?,
                method: list_method,
                args: self.lower_all(args)?,
            }),
            None => Ok(ExprKind::Unsupported),
        }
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
    /// record desugarings live there); the raise-handling `catch` and the
    /// explicit `return` are non-local control (LC10) and lower to a spanned
    /// [`StmtKind::Unsupported`], which codegen rejects — the pre-LC2
    /// behavior, preserved.
    fn lower_stmt(&mut self, stmt: &hir::Stmt) -> Result<(), LowerError> {
        let kind = match &stmt.kind {
            hir::StmtKind::Let { pattern, value } => {
                return self.lower_let_stmt(pattern, *value, stmt.span);
            }
            hir::StmtKind::Expr(e) => StmtKind::Expr(self.lower_expr(*e)?),
            hir::StmtKind::Return(_) | hir::StmtKind::Catch { .. } => StmtKind::Unsupported,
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

mod error;
mod facts;
mod list_lower;
mod match_lower;
mod payload_lower;
mod record_lower;
mod stamps;
mod str_lower;
mod synthetic;

pub use error::LowerError;
pub use facts::{PayloadSlot, VariantFacts, VariantLayout};
pub use stamps::GenericStamps;
use synthetic::synthetic_base;

/// Parse an `Int` literal's value from its source span (LC2: folded here, once
/// — the manifest-read discipline's single reader).
fn read_int(src: &str, span: Span) -> Result<i64, LowerError> {
    src.get(span.start.0 as usize..span.end.0 as usize)
        .and_then(|t| t.trim().parse::<i64>().ok())
        .ok_or(LowerError::IntLiteral(span))
}

/// Decode a `String` literal's unescaped text from its source span: trim the
/// span's whitespace trivia, strip the `"` delimiters, and decode the
/// conservative floor escape table (`\\` `\"` `\n` `\t` `\r` `\0`), mirroring
/// the lexer's `consume_string_escape` one-for-one. The lexer already
/// validated escapes, so a failure here is defensive.
fn read_str(src: &str, span: Span) -> Result<String, LowerError> {
    let text = src
        .get(span.start.0 as usize..span.end.0 as usize)
        .ok_or(LowerError::StrLiteral(span))?
        .trim();
    let inner = text
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .ok_or(LowerError::StrLiteral(span))?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next() {
            Some('\\') => '\\',
            Some('n') => '\n',
            Some('t') => '\t',
            Some('r') => '\r',
            Some('0') => '\0',
            Some('"') => '"',
            _ => return Err(LowerError::StrLiteral(span)),
        });
    }
    Ok(out)
}
