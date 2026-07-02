//! The `HIR → Floor IR` pass — F1's stub: a per-function, parallelizable,
//! near-identity recursive walk.
//!
//! [`lower_body`] walks a typed [`ck_hir::Body`] from its root and produces a
//! structurally-equivalent [`floor_ir::Body`]. At F1 there is **no desugaring**:
//! `Lit → Lit`, `Block → Block`, `BinaryOp → BinaryOp`, and so on. The forms the
//! current front-end frame does not yet model (`match`, `with`, records, lists,
//! field / method access, type tests) lower to a single spanned
//! [`floor_ir::ExprKind::Unsupported`] — exactly as the HIR body-lowering does
//! for forms outside *its* frame. The desugarings that justify a separate IR
//! (defer-wrapping, match decision trees, closure capture, monomorphization)
//! arrive in later slices.
//!
//! Two side-tables are written as the walk proceeds, mirroring the
//! [`TypeckResults`](ck_types::TypeckResults) pattern: the **source span** rides
//! on every Floor IR node (the projection invariant — copied node-for-node from
//! the HIR), and the **computed type** is copied from `types` into the Floor IR
//! body's own type map, re-keyed to the freshly-allocated Floor IR
//! [`ExprId`](floor_ir::ExprId). The HIR stays immutable throughout; the Floor
//! IR is a fresh owned tree.

use ck_hir::{self as hir, ExprId as HirExprId, Symbol};
use ck_types::TypeckResults;

use crate::floor_ir::{self, ExprId, ExprKind, FieldBind, LetBinding, ListMethod, Stmt, StmtKind};

/// The interned names of the mock-state list-mutation methods (slice E4), so F1
/// can classify a [`hir::ExprKind::MethodCall`] into a [`ListMethod`] without a
/// codegen-side interner. The driver interns them once (it owns the interner)
/// and threads them into [`lower_body_with`]; a body with no method call — every
/// non-mock body — lowers with the [`default`](ListMethods::default) empty set,
/// where no method matches and a `MethodCall` stays `Unsupported`.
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
/// `types` supplies the per-`ExprId` computed types the type checker recorded
/// for `hir`; each is copied onto the corresponding Floor IR node. The
/// [`ListMethods`] set is empty — no [`hir::ExprKind::MethodCall`] classifies,
/// so every one stays `Unsupported`; a body that lowers `.append` / `.clear`
/// (a mock op / seed body, E4) uses [`lower_body_with`] instead.
#[must_use]
pub fn lower_body(hir: &hir::Body, types: &TypeckResults) -> floor_ir::Body {
    lower_body_with(hir, types, ListMethods::default(), &[])
}

/// Lower one typed HIR body, classifying `receiver.append(e)` / `receiver.clear()`
/// method-call sugar into [`ExprKind::ListMutate`] using the interned method
/// names in `methods` (slice E4). `local_names` maps each [`LocalId`] (by dense
/// index) to its binder's interned name — the driver supplies it from the
/// resolver's per-body locals so a record destructure `let Point { x, y } = r`
/// can lower its pun binders to field-name → local [`FieldBind`]s (R2c);
/// [`ck_lower`] holds no interner, so the names arrive already interned. An empty
/// slice (a body with no record destructure to lower, or a call site that does
/// not thread them) makes every compound pattern lower to a `Simple(None)` binding
/// codegen rejects — honest, never a silent mis-bind. Every other behaviour
/// matches [`lower_body`].
#[must_use]
pub fn lower_body_with(
    hir: &hir::Body,
    types: &TypeckResults,
    methods: ListMethods,
    local_names: &[Symbol],
) -> floor_ir::Body {
    let mut cx = Lowering {
        hir,
        types,
        methods,
        local_names,
        builder: floor_ir::BodyBuilder::new(),
    };
    let root = cx.lower_expr(hir.root());
    cx.builder.finish(root)
}

/// Per-body lowering state: the source HIR body being walked, its recorded
/// types, the mock-state method names to classify, the per-`LocalId` binder names
/// (for record-destructure field matching), and the Floor IR arena builder being
/// filled.
struct Lowering<'a> {
    hir: &'a hir::Body,
    types: &'a TypeckResults,
    methods: ListMethods,
    local_names: &'a [Symbol],
    builder: floor_ir::BodyBuilder,
}

impl Lowering<'_> {
    /// Lower one HIR expression node, returning the [`ExprId`] of the Floor IR
    /// node it produced. Children are lowered first (so their ids exist before
    /// the parent references them), then the parent is allocated and its
    /// computed type is copied onto it.
    fn lower_expr(&mut self, hid: HirExprId) -> ExprId {
        let node = self.hir.expr(hid);
        let kind = match &node.kind {
            hir::ExprKind::Lit(lit) => ExprKind::Lit(*lit),
            hir::ExprKind::Ref(res) => ExprKind::Ref(*res),
            hir::ExprKind::Call { callee, args } => ExprKind::Call {
                callee: self.lower_expr(*callee),
                args: args.iter().map(|a| self.lower_expr(*a)).collect(),
            },
            hir::ExprKind::BinaryOp { op, lhs, rhs } => ExprKind::BinaryOp {
                op: *op,
                lhs: self.lower_expr(*lhs),
                rhs: self.lower_expr(*rhs),
            },
            hir::ExprKind::UnaryOp { op, operand } => ExprKind::UnaryOp {
                op: *op,
                operand: self.lower_expr(*operand),
            },
            hir::ExprKind::Block { stmts, tail } => {
                let stmts = stmts.iter().map(|s| self.lower_stmt(s)).collect();
                let tail = tail.map(|t| self.lower_expr(t));
                ExprKind::Block { stmts, tail }
            }
            // Record construction / field projection (P2.2). The HIR carries a
            // head `ty` (diagnostic + type-stage input); lowering drops it —
            // codegen computes the frame layout from the field order alone. A
            // field's name is preserved so a projection matches it to its slot.
            hir::ExprKind::Record { fields, .. } => ExprKind::Record {
                fields: fields
                    .iter()
                    .map(|f| floor_ir::FieldInit {
                        name: f.name,
                        value: self.lower_expr(f.value),
                    })
                    .collect(),
            },
            hir::ExprKind::FieldAccess {
                receiver,
                field_name,
            } => ExprKind::FieldAccess {
                receiver: self.lower_expr(*receiver),
                field_name: *field_name,
            },
            // List construction / index-read (P2.4). Near-identity: the element
            // stride + arena buffer are codegen decisions, so lowering only
            // preserves the element / operand shape.
            hir::ExprKind::List { elements } => ExprKind::List {
                elements: elements.iter().map(|e| self.lower_expr(*e)).collect(),
            },
            hir::ExprKind::Index { receiver, index } => ExprKind::Index {
                receiver: self.lower_expr(*receiver),
                index: self.lower_expr(*index),
            },
            // Method-call sugar (`xs.append(e)` / `xs.clear()`, E4).
            hir::ExprKind::MethodCall {
                receiver,
                method,
                args,
                ..
            } => self.lower_method_call(*receiver, *method, args),
            // `match <scrutinee> { arm* }` — the value-position branch primitive
            // (R2b). Lowered to a real `ExprKind::Match` when every arm is
            // unguarded and its pattern is in the scalar frame (literal / wildcard
            // / binder); any guard or out-of-frame pattern takes the whole match
            // to `Unsupported` (destructuring + guards + variant/list are R2c).
            hir::ExprKind::Match { scrutinee, arms } => self.lower_match(*scrutinee, arms),
            // Out of this slice's frame — lowered to a single spanned placeholder
            // (the desugaring lands in a later slice). The whole subtree is
            // dropped: the placeholder is a leaf, mirroring the HIR's own
            // out-of-frame `Unsupported`.
            _ => ExprKind::Unsupported,
        };
        let id = self.builder.alloc(kind, node.span);
        self.record_type(id, hid);
        id
    }

    /// Lower method-call sugar (E4): classify the method name into a
    /// [`ListMethod`] and, for a recognized `append` / `clear`, lower to a
    /// [`ExprKind::ListMutate`] over the lowered receiver + args. Any other
    /// method (or a body with no registered method names) is out of frame and
    /// lowers to the [`ExprKind::Unsupported`] placeholder.
    fn lower_method_call(
        &mut self,
        receiver: HirExprId,
        method: Symbol,
        args: &[HirExprId],
    ) -> ExprKind {
        match self.classify_method(method) {
            Some(list_method) => ExprKind::ListMutate {
                receiver: self.lower_expr(receiver),
                method: list_method,
                args: args.iter().map(|a| self.lower_expr(*a)).collect(),
            },
            None => ExprKind::Unsupported,
        }
    }

    /// Classify a method-call name into a [`ListMethod`], or `None` if it is
    /// neither `append` nor `clear` (out of the E4 mutation frame). The names
    /// are matched by interned identity against the driver-supplied set, so no
    /// interner is needed here.
    fn classify_method(&self, method: Symbol) -> Option<ListMethod> {
        if Some(method) == self.methods.append {
            Some(ListMethod::Append)
        } else if Some(method) == self.methods.clear {
            Some(ListMethod::Clear)
        } else {
            None
        }
    }

    /// Lower a `match` to a Floor IR [`ExprKind::Match`] (R2b / R2d) — the branch
    /// primitive — **iff** every arm's pattern is in frame: a literal, a wildcard,
    /// a binder, or a bare-variant head (R2d). A `when` guard is in frame too (its
    /// bool expression lowers recursively, R2d). A single out-of-frame pattern (a
    /// variant *with* subpatterns — payload destructuring — or a list / type-assert
    /// pattern) takes the whole match to [`ExprKind::Unsupported`] (the honest
    /// total form: nothing is silently dropped, and codegen never sees a
    /// half-lowered match). The scrutinee, each guard, and each body lower
    /// recursively.
    fn lower_match(&mut self, scrutinee: HirExprId, arms: &[hir::Arm]) -> ExprKind {
        let Some(patterns) = arms
            .iter()
            .map(arm_pattern)
            .collect::<Option<Vec<floor_ir::ArmPattern>>>()
        else {
            return ExprKind::Unsupported;
        };
        let scrutinee = self.lower_expr(scrutinee);
        let arms = arms
            .iter()
            .zip(patterns)
            .map(|(arm, pattern)| floor_ir::MatchArm {
                pattern,
                guard: arm.guard.map(|g| self.lower_expr(g)),
                body: self.lower_expr(arm.body),
            })
            .collect();
        ExprKind::Match { scrutinee, arms }
    }

    /// Lower one HIR block statement into a Floor IR statement, recursing into
    /// the expressions it holds. The raise-handling `catch` is out of frame and
    /// lowers to a spanned [`StmtKind::Unsupported`].
    fn lower_stmt(&mut self, stmt: &hir::Stmt) -> Stmt {
        let kind = match &stmt.kind {
            // Destructuring is a language primitive (R2c): the HIR `Let` carries
            // the full irrefutable [`hir::Pattern`], reduced here to the
            // codegen-facing [`LetBinding`] — a simple binder, a record
            // destructure (field-name → local), or the pure `[..rest]` whole-list
            // bind. A not-yet-lowered shape becomes `Simple(None)`, which codegen
            // rejects as `Unsupported` (honest: no silent mis-bind).
            hir::StmtKind::Let { pattern, value } => StmtKind::Let {
                binding: self.lower_let_binding(&pattern.kind),
                value: self.lower_expr(*value),
            },
            hir::StmtKind::Expr(e) => StmtKind::Expr(self.lower_expr(*e)),
            hir::StmtKind::Return(v) => StmtKind::Return(v.map(|e| self.lower_expr(e))),
            hir::StmtKind::Catch { .. } => StmtKind::Unsupported,
        };
        Stmt {
            kind,
            span: stmt.span,
        }
    }

    /// Reduce a `let` pattern to its codegen-facing [`LetBinding`] (R2c). The
    /// irrefutable shapes the run path binds:
    ///
    /// - [`Binder`](hir::PatternKind::Binder) → [`LetBinding::Simple`]`(Some)` —
    ///   the R2a simple `let x = e`.
    /// - [`Wildcard`](hir::PatternKind::Wildcard) → `Simple(None)` — evaluated for
    ///   effect, bound to nothing.
    /// - A record destructure (a [`Variant`](hir::PatternKind::Variant) shape
    ///   whose every sub-pattern is a pun `Binder`) → [`LetBinding::Record`], one
    ///   [`FieldBind`] per binder keyed by the binder's own interned name (the
    ///   field name a pun `{ x, y }` destructures). A renaming or nested field
    ///   pattern, or a binder whose name is unavailable, drops the whole
    ///   destructure to `Simple(None)`.
    /// - The pure `[..rest]` list ([`List`](hir::PatternKind::List) of a single
    ///   [`Rest`](hir::PatternKind::Rest)`{ Some }`) → [`LetBinding::RestList`].
    ///
    /// Every other shape (nested destructure, list-element pattern, type-assert)
    /// is `Simple(None)` — codegen `Unsupported`-rejects it, never a silent bind.
    fn lower_let_binding(&self, kind: &hir::PatternKind) -> LetBinding {
        match kind {
            hir::PatternKind::Binder(local) => LetBinding::Simple(Some(*local)),
            hir::PatternKind::Variant { subpatterns } => self.record_binding(subpatterns),
            hir::PatternKind::List { elements } => rest_binding(elements),
            // `Wildcard` (bind nothing, evaluate for effect) and every other shape
            // (nested destructure, list-element pattern, type-assert) → `Simple(None)`;
            // codegen `Unsupported`-rejects it, never a silent bind.
            _ => LetBinding::Simple(None),
        }
    }

    /// Reduce a record-shaped `let` pattern's sub-patterns to a
    /// [`LetBinding::Record`]. Each sub-pattern must be a pun [`Binder`] whose
    /// interned name (looked up in `local_names`) is the destructured field's
    /// name; any non-binder sub-pattern (a nested destructure) or a binder with no
    /// recorded name drops the whole destructure to `Simple(None)` (codegen
    /// rejects it — honest). An empty field set is `Simple(None)` too (nothing to
    /// bind).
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
    /// the freshly-allocated Floor IR node `id`. In the real pipeline the
    /// `types` table is total, so this always finds an entry; a missing entry is
    /// simply not recorded (the Floor IR type side-table mirrors what it was
    /// given).
    fn record_type(&mut self, id: ExprId, hid: HirExprId) {
        if let Some(ty) = self.types.types.get(&hid) {
            self.builder.record_type(id, ty.clone());
        }
    }
}

/// Reduce a list-shaped `let` pattern to a [`LetBinding::RestList`] iff it is the
/// one irrefutable list pattern — a single `[..rest]` capturing element (E0731).
/// Any other element shape (a fixed element, a bare `..`, a non-empty prefix) is
/// refutable under bounded-list semantics and never reaches a `let` that
/// type-checks, so it drops to [`LetBinding::Simple`]`(None)`. A free function: it
/// reads no per-body state (the rest binder rides on the pattern itself).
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

/// Reduce one HIR match arm's **pattern** to a Floor IR [`floor_ir::ArmPattern`],
/// or `None` when the pattern is outside the branch frame — a variant pattern
/// *with* subpatterns (payload destructuring — no payload-variant layout yet,
/// P2.3 is tag-only) or a pattern kind the scalar / tag branch primitive cannot
/// dispatch (list / type-assert / `Rest` / parser-recovered `Other`). A `None`
/// from any arm takes the whole match to [`ExprKind::Unsupported`] (see
/// [`Lowering::lower_match`]). The arm's `when` guard is handled by the caller —
/// it is in frame (a runtime bool filter, R2d), not a disqualifier. The literal /
/// variant value is not read here — codegen recovers a literal from `span` and a
/// bare-variant tag from the driver's span→tag map (no `src` / interner in this
/// pass), so the reduction keeps only the span.
fn arm_pattern(arm: &hir::Arm) -> Option<floor_ir::ArmPattern> {
    match &arm.pattern.kind {
        hir::PatternKind::Wildcard => Some(floor_ir::ArmPattern::Wildcard),
        hir::PatternKind::Binder(local) => Some(floor_ir::ArmPattern::Binder(*local)),
        hir::PatternKind::Literal => Some(floor_ir::ArmPattern::Literal {
            span: arm.pattern.span,
        }),
        // A BARE variant head (`Color::Red`) — no subpatterns — dispatches by tag
        // (R2d). A variant WITH subpatterns is payload destructuring, which has no
        // runtime layout yet (P2.3 = lone tag), so it is out of frame (`None`);
        // `record::project_field` will destructure the payload when layout lands.
        hir::PatternKind::Variant { subpatterns } if subpatterns.is_empty() => {
            Some(floor_ir::ArmPattern::Variant {
                span: arm.pattern.span,
            })
        }
        _ => None,
    }
}
