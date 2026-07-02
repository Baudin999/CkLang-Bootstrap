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
//!   op). The `String`-`+`, `String` `==`, and every operator in an untyped
//!   body (the mock sliver) stay the transitional [`ExprKind::BinaryOp`] until
//!   LC4 / the mock-typing follow-up.
//! - **block flattening** — nested HIR `Block`s dissolve into the current
//!   Floor block's statement list; the body's tail becomes the
//!   [`Terminator::Return`] operand.
//! - **scalar `match` → a decision tree** — the pass evaluates the scrutinee
//!   once into a synthetic local, lays a chain of test blocks (`IntOp::Eq`
//!   compare + [`Terminator::Branch`]), gives `when` guards their fall-through
//!   blocks (guard-false → the next arm's test, never the merge), and merges
//!   every arm's value through a **merge-block parameter**. An exhaustive
//!   no-catch-all chain terminates its impossible fallthrough with
//!   [`Terminator::Trap`]. Bare-variant arms compare against the P2.3 tag from
//!   the driver-threaded [`MatchArmTags`] map (`ck_lower ↛ ck_resolve`: the
//!   driver resolves the head off the CST and hands the span→tag map down).
//!
//! A `match` the pass cannot desugar — a payload subpattern (`Some(x)`, LC5),
//! a list / type-assert pattern — is an honest [`LowerError`]: with the
//! high-level `Match` node gone there is nothing half-lowered to hide behind.
//!
//! Two invariants carry through every desugaring: the **projection** (every
//! synthesized node inherits the source span it desugared from) and the **type
//! side-table** (each 1:1-lowered node keeps its checked type; synthesized
//! nodes derive one where it is defined — a compare is `Bool`, a scrutinee
//! reference is the scrutinee's type).

use std::collections::HashMap;

use ck_hir::{self as hir, ExprId as HirExprId, LocalId, Symbol};
use ck_span::Span;
use ck_types::{Primitive, Ty, TypeckResults};

use crate::floor_ir::{
    self, BlockId, ConstVal, ExprId, ExprKind, FieldBind, IntBinOp, LetBinding, ListMethod, Stmt,
    StmtKind, Terminator,
};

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

/// The driver-settled **match-arm variant tag** map (R2d, moved into the pass
/// at LC2): each bare-variant match-arm head pattern (`Color::Red -> …`) keyed
/// by its **pattern span** to the P2.3 integer tag of the variant it names.
/// The head `TypeId` is not in the HIR and `ck_lower` must not depend on
/// `ck_resolve` / `ck_types`' resolvers, so the driver reads each arm's head
/// off the CST ([`ck_types::read_variant_pattern_head`]) *before* lowering and
/// hands this map down; the pass folds the tag into the decision tree's
/// compare constant. Keyed by `Span` (globally unique in the closure).
#[derive(Debug, Default, Clone)]
pub struct MatchArmTags {
    by_arm: HashMap<Span, i64>,
}

impl MatchArmTags {
    /// An empty map.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record that the bare-variant arm pattern at `span` names a variant of
    /// integer tag `tag`.
    pub fn insert(&mut self, span: Span, tag: i64) {
        self.by_arm.insert(span, tag);
    }

    /// The tag of the bare-variant arm pattern at `span`, if the driver
    /// resolved one.
    #[must_use]
    fn lookup(&self, span: Span) -> Option<i64> {
        self.by_arm.get(&span).copied()
    }
}

/// A construct the pass cannot lower yet — a **real compile error**, surfaced
/// by the driver like a codegen failure (the honesty rule: never a guessed
/// lowering, never a half-desugared node).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LowerError {
    /// A `match` outside the scalar frame: a variant pattern *with*
    /// subpatterns (payload destructuring — LC5), or a list / type-assert
    /// pattern. Carries the whole match's source span.
    UnsupportedMatch(Span),
    /// A bare-variant match-arm head with no tag in the driver-threaded
    /// [`MatchArmTags`] map (an emit path that does not support variant arms
    /// yet — the actor / test / mock bodies thread an empty map).
    MissingVariantTag(Span),
    /// An `Int` literal (or literal pattern) whose source text could not be
    /// read as a base-10 integer.
    IntLiteral(Span),
    /// A `String` literal whose source text could not be read — not
    /// quote-delimited, or an escape outside the conservative floor table.
    StrLiteral(Span),
}

impl std::fmt::Display for LowerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedMatch(span) => write!(
                f,
                "unsupported `match` at {span:?}: payload destructuring / list / \
                 type-assert patterns do not lower yet (LC5)"
            ),
            Self::MissingVariantTag(span) => write!(
                f,
                "no variant tag resolved for the match-arm pattern at {span:?} \
                 (bare-variant arms lower on the `fn main` path only)"
            ),
            Self::IntLiteral(span) => write!(f, "unreadable Int literal at {span:?}"),
            Self::StrLiteral(span) => write!(f, "unreadable String literal at {span:?}"),
        }
    }
}

impl std::error::Error for LowerError {}

/// Lower one typed HIR body into a [`floor_ir::Body`]. A per-function pass: no
/// global state, no cross-function dependency, so bodies lower in parallel.
///
/// `types` supplies the per-`ExprId` computed types the checker recorded for
/// `hir`; `src` is the body's source text (literal values fold here — LC2).
/// The [`ListMethods`] / binder-name / match-tag inputs are empty; a body that
/// needs them uses [`lower_body_with`].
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
        &MatchArmTags::default(),
    )
}

/// Lower one typed HIR body with the full driver-settled inputs: the interned
/// mock-mutation method names (`methods`, E4), the per-[`LocalId`] binder
/// names (`local_names`, R2c record destructures — `ck_lower` holds no
/// interner), and the bare-variant match-arm tag map (`match_tags`, R2d — the
/// decision tree's compare constants). Every other behaviour matches
/// [`lower_body`].
///
/// # Errors
/// A [`LowerError`] for a construct the pass cannot desugar (see the enum).
pub fn lower_body_with(
    hir: &hir::Body,
    types: &TypeckResults,
    src: &str,
    methods: ListMethods,
    local_names: &[Symbol],
    match_tags: &MatchArmTags,
) -> Result<floor_ir::Body, LowerError> {
    let root = hir.root();
    let root_span = hir.expr(root).span;
    let mut cx = Lowering {
        hir,
        types,
        src,
        methods,
        local_names,
        match_tags,
        builder: floor_ir::BodyBuilder::new(root_span),
        current: BlockId(0),
        next_synthetic: synthetic_base(hir, local_names),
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
    match_tags: &'a MatchArmTags,
    builder: floor_ir::BodyBuilder,
    current: BlockId,
    next_synthetic: u32,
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
            hir::ExprKind::Ref(res) => ExprKind::Ref(*res),
            hir::ExprKind::Call { callee, args } => ExprKind::Call {
                callee: self.lower_expr(*callee)?,
                args: self.lower_all(args)?,
            },
            hir::ExprKind::BinaryOp { op, lhs, rhs } => self.lower_binary(hid, *op, *lhs, *rhs)?,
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
                fields: fields
                    .iter()
                    .map(|f| {
                        Ok(floor_ir::FieldInit {
                            name: f.name,
                            value: self.lower_expr(f.value)?,
                        })
                    })
                    .collect::<Result<_, LowerError>>()?,
            },
            hir::ExprKind::FieldAccess {
                receiver,
                field_name,
            } => ExprKind::FieldAccess {
                receiver: self.lower_expr(*receiver)?,
                field_name: *field_name,
            },
            hir::ExprKind::List { elements } => ExprKind::List {
                elements: self.lower_all(elements)?,
            },
            hir::ExprKind::Index { receiver, index } => ExprKind::Index {
                receiver: self.lower_expr(*receiver)?,
                index: self.lower_expr(*index)?,
            },
            hir::ExprKind::MethodCall {
                receiver,
                method,
                args,
                ..
            } => self.lower_method_call(*receiver, *method, args)?,
            // The scalar `match` → decision tree (the LC2 centerpiece). The
            // desugaring owns its own blocks and returns the merge-param
            // reference directly.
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
    fn lower_all(&mut self, ids: &[HirExprId]) -> Result<Vec<ExprId>, LowerError> {
        ids.iter().map(|&a| self.lower_expr(a)).collect()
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
    /// [`ExprKind::BinaryOp`] (String `+` / String `==` / any operator in an
    /// untyped body — codegen still dispatches those by operand shape).
    ///
    /// - `-` `*` `!=` `<` `>` `<=` `>=` fold unconditionally: no codegen path
    ///   ever shape-dispatched them, so the primitive form is 1:1.
    /// - `+` folds iff the node's own checked type is `Int` (a `String`-typed
    ///   or untyped `+` is the concat candidate — LC4 / the arena walk).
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

    /// Lower one HIR block statement into the current Floor block. The
    /// raise-handling `catch` and the explicit `return` are non-local control
    /// (LC10) and lower to a spanned [`StmtKind::Unsupported`], which codegen
    /// rejects — the pre-LC2 behavior, preserved.
    fn lower_stmt(&mut self, stmt: &hir::Stmt) -> Result<(), LowerError> {
        let kind = match &stmt.kind {
            hir::StmtKind::Let { pattern, value } => StmtKind::Let {
                binding: self.lower_let_binding(&pattern.kind),
                value: self.lower_expr(*value)?,
            },
            hir::StmtKind::Expr(e) => StmtKind::Expr(self.lower_expr(*e)?),
            hir::StmtKind::Return(_) | hir::StmtKind::Catch { .. } => StmtKind::Unsupported,
        };
        let block = self.current;
        self.builder.push_stmt(
            block,
            Stmt {
                kind,
                span: stmt.span,
            },
        );
        Ok(())
    }

    /// Reduce a `let` pattern to its codegen-facing [`LetBinding`] (R2c) — see
    /// [`LetBinding`] for the admitted shapes. Anything else is
    /// `Simple(None)`, which codegen rejects (never a silent mis-bind).
    fn lower_let_binding(&self, kind: &hir::PatternKind) -> LetBinding {
        match kind {
            hir::PatternKind::Binder(local) => LetBinding::Simple(Some(*local)),
            hir::PatternKind::Variant { subpatterns } => self.record_binding(subpatterns),
            hir::PatternKind::List { elements } => rest_binding(elements),
            _ => LetBinding::Simple(None),
        }
    }

    /// Reduce a record-shaped `let` pattern's sub-patterns to a
    /// [`LetBinding::Record`]. Each sub-pattern must be a pun binder whose
    /// interned name (from `local_names`) is the destructured field's name;
    /// any other shape drops the whole destructure to `Simple(None)`.
    fn record_binding(&self, subpatterns: &[hir::Pattern]) -> LetBinding {
        let mut binds = Vec::with_capacity(subpatterns.len());
        for sub in subpatterns {
            let hir::PatternKind::Binder(local) = sub.kind else {
                return LetBinding::Simple(None);
            };
            let Some(&field_name) = self.local_names.get(local.0 as usize) else {
                return LetBinding::Simple(None);
            };
            binds.push(FieldBind { field_name, local });
        }
        if binds.is_empty() {
            return LetBinding::Simple(None);
        }
        LetBinding::Record(binds)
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

mod match_lower;

/// The first [`LocalId`] index safely above every local the HIR body binds or
/// references (binders in `let` / arm patterns, `Ref(Local)` reads — including
/// parameters, which are read through `Ref`) *and* above the resolver's binder
/// list when threaded. Synthetic locals (a match scrutinee temp, a merge
/// param) allocate from here, so they can never shadow a real local a later
/// read depends on.
fn synthetic_base(hir: &hir::Body, local_names: &[Symbol]) -> u32 {
    let mut base = u32::try_from(local_names.len()).unwrap_or(u32::MAX);
    let mut bump = |l: LocalId| base = base.max(l.0.saturating_add(1));
    for expr in hir.iter() {
        match &expr.kind {
            hir::ExprKind::Ref(hir::Resolution::Local(l)) => bump(*l),
            hir::ExprKind::Block { stmts, .. } => {
                for stmt in stmts {
                    match &stmt.kind {
                        hir::StmtKind::Let { pattern, .. } => pattern_locals(pattern, &mut bump),
                        hir::StmtKind::Catch { binder, .. } => {
                            if let Some(l) = binder {
                                bump(*l);
                            }
                        }
                        hir::StmtKind::Expr(_) | hir::StmtKind::Return(_) => {}
                    }
                }
            }
            hir::ExprKind::Match { arms, .. } => {
                for arm in arms {
                    pattern_locals(&arm.pattern, &mut bump);
                }
            }
            _ => {}
        }
    }
    base
}

/// Visit every [`LocalId`] a pattern binds (recursing into sub-patterns).
fn pattern_locals(pattern: &hir::Pattern, bump: &mut impl FnMut(LocalId)) {
    match &pattern.kind {
        hir::PatternKind::Binder(l) => bump(*l),
        hir::PatternKind::TypeAssert { binder } | hir::PatternKind::Rest { binder } => {
            if let Some(l) = binder {
                bump(*l);
            }
        }
        hir::PatternKind::Variant { subpatterns } => {
            for sub in subpatterns {
                pattern_locals(sub, bump);
            }
        }
        hir::PatternKind::List { elements } => {
            for sub in elements {
                pattern_locals(sub, bump);
            }
        }
        hir::PatternKind::Wildcard | hir::PatternKind::Literal | hir::PatternKind::Other => {}
    }
}

/// Reduce a list-shaped `let` pattern to a [`LetBinding::RestList`] iff it is
/// the one irrefutable list pattern — a single `[..rest]` capturing element
/// (E0731); anything else drops to `Simple(None)`.
fn rest_binding(elements: &[hir::Pattern]) -> LetBinding {
    if let [only] = elements
        && let hir::PatternKind::Rest {
            binder: Some(local),
        } = only.kind
    {
        return LetBinding::RestList(local);
    }
    LetBinding::Simple(None)
}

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
