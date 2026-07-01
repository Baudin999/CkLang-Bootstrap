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

use ck_hir::{self as hir, ExprId as HirExprId};
use ck_types::TypeckResults;

use crate::floor_ir::{self, ExprId, ExprKind, Stmt, StmtKind};

/// Lower one typed HIR body into a [`floor_ir::Body`]. A per-function pass: no
/// global state, no cross-function dependency, so bodies lower in parallel.
///
/// `types` supplies the per-`ExprId` computed types the type checker recorded
/// for `hir`; each is copied onto the corresponding Floor IR node.
#[must_use]
pub fn lower_body(hir: &hir::Body, types: &TypeckResults) -> floor_ir::Body {
    let mut cx = Lowering {
        hir,
        types,
        builder: floor_ir::BodyBuilder::new(),
    };
    let root = cx.lower_expr(hir.root());
    cx.builder.finish(root)
}

/// Per-body lowering state: the source HIR body being walked, its recorded
/// types, and the Floor IR arena builder being filled.
struct Lowering<'a> {
    hir: &'a hir::Body,
    types: &'a TypeckResults,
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

    /// Lower one HIR block statement into a Floor IR statement, recursing into
    /// the expressions it holds. The raise-handling `catch` is out of frame and
    /// lowers to a spanned [`StmtKind::Unsupported`].
    fn lower_stmt(&mut self, stmt: &hir::Stmt) -> Stmt {
        let kind = match &stmt.kind {
            hir::StmtKind::Let { binder, value } => StmtKind::Let {
                binder: *binder,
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
