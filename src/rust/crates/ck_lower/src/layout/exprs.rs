//! The Floor IR read surface the [frame-layout law](super) classifies over —
//! one trait, two implementors, so the shape law has exactly one implementation
//! regardless of which side calls it: the finished [`Body`] (codegen's
//! transitional width lookups) and the in-progress [`BodyBuilder`] (the pass
//! planning layouts mid-lowering).

use std::sync::Arc;

use ck_hir::{LeafRepr, TypeId};
use ck_types::Ty;

use crate::floor_ir::{Body, BodyBuilder, ExprId, ExprKind};

use super::RecordLayout;

/// Read access to a Floor IR expression arena — see the module docs.
pub trait FloorExprs {
    /// The expression node behind `id`.
    fn kind(&self, id: ExprId) -> &ExprKind;
    /// The recorded (LC1) type of `id`, if any.
    fn recorded_ty(&self, id: ExprId) -> Option<&Ty>;
    /// The machine repr of the declared scalar leaf `id` names, if it names
    /// one — read off the body's settled [`ck_hir::LeafReprs`] snapshot, so the
    /// shape law can classify a leaf-typed local with no name consult.
    fn leaf(&self, id: TypeId) -> Option<LeafRepr>;
    /// The well-known `List` id — see the field doc on `ck_hir`'s interner.
    fn list_id(&self) -> Option<TypeId>;
    /// The shared value-type ABI [`RecordLayout`] of `id`, if `id` has a row in
    /// the body's threaded [`super::RecordLayouts`] snapshot — so the shape law
    /// classifies a declared-type node (a `Call`, a `Record` literal, a
    /// projection, a `newtype`'s flat descriptor) by its `TypeId`'s layout and
    /// [`super::Crossing`], never by a name.
    fn record_layout(&self, id: TypeId) -> Option<Arc<RecordLayout>>;
}

impl FloorExprs for Body {
    fn kind(&self, id: ExprId) -> &ExprKind {
        &self.expr(id).kind
    }

    fn recorded_ty(&self, id: ExprId) -> Option<&Ty> {
        self.type_of(id)
    }

    fn leaf(&self, id: TypeId) -> Option<LeafRepr> {
        self.leaf_reprs().get(id)
    }

    fn list_id(&self) -> Option<TypeId> {
        Self::list_id(self)
    }

    fn record_layout(&self, id: TypeId) -> Option<Arc<RecordLayout>> {
        self.record_layouts().get(&id).map(Arc::clone)
    }
}

impl FloorExprs for BodyBuilder {
    fn kind(&self, id: ExprId) -> &ExprKind {
        &self.expr(id).kind
    }

    fn recorded_ty(&self, id: ExprId) -> Option<&Ty> {
        self.type_of(id)
    }

    fn leaf(&self, id: TypeId) -> Option<LeafRepr> {
        self.leaf_reprs().get(id)
    }

    fn list_id(&self) -> Option<TypeId> {
        Self::list_id(self)
    }

    fn record_layout(&self, id: TypeId) -> Option<Arc<RecordLayout>> {
        self.record_layouts().get(&id).map(Arc::clone)
    }
}
