//! The Floor IR read surface the [frame-layout law](super) classifies over —
//! one trait pair, three implementors, so the shape law has exactly one
//! implementation regardless of which side calls it: the finished [`Body`]
//! (codegen's transitional width lookups), the in-progress [`BodyBuilder`] (the
//! pass planning layouts mid-lowering), and [`Snapshots`] — the two settled
//! tables alone, for a boundary resolver that holds them but no body.
//!
//! The split is what a classifier NEEDS. Deciding the shape of a **type** reads
//! only the two `TypeId`-keyed snapshots ([`TypeShapes`]); deciding the shape of
//! a **value** additionally reads the expression arena ([`FloorExprs`]). Codegen
//! builds a `fn` signature from types with no body in hand, and before this
//! split it had to answer that question a second way — which is how a union's
//! parameter width came to disagree with the same union's argument width.

use std::sync::Arc;

use ck_hir::{LeafRepr, LeafReprs, TypeId};
use ck_types::Ty;

use crate::floor_ir::{Body, BodyBuilder, ExprId, ExprKind};

use super::{RecordLayout, RecordLayouts};

/// The two settled `TypeId`-keyed snapshots the **type**-side shape law reads —
/// see the module docs.
pub trait TypeShapes {
    /// The machine repr of the declared scalar leaf `id` names, if it names
    /// one — read off the body's settled [`ck_hir::LeafReprs`] snapshot, so the
    /// shape law can classify a leaf-typed local with no name consult.
    fn leaf(&self, id: TypeId) -> Option<LeafRepr>;
    /// The shared value-type ABI [`RecordLayout`] of `id`, if `id` has a row in
    /// the threaded [`RecordLayouts`] snapshot — so the shape law classifies a
    /// declared-type node (a `Call`, a `Record` literal, a projection, a
    /// `newtype`'s flat descriptor) by its `TypeId`'s layout and
    /// [`super::Crossing`], never by a name.
    fn record_layout(&self, id: TypeId) -> Option<Arc<RecordLayout>>;
}

/// Read access to a Floor IR expression arena — see the module docs.
pub trait FloorExprs: TypeShapes {
    /// The expression node behind `id`.
    fn kind(&self, id: ExprId) -> &ExprKind;
    /// The recorded (LC1) type of `id`, if any.
    fn recorded_ty(&self, id: ExprId) -> Option<&Ty>;
    /// The well-known `List` id — see the field doc on `ck_hir`'s interner.
    fn list_id(&self) -> Option<TypeId>;
}

/// The two settled snapshots, held on their own — a [`TypeShapes`] with no
/// expression arena behind it. Codegen's `fn`-signature builder classifies a
/// declared parameter / return type through this, so the width a boundary
/// declares and the width a value crosses at come from ONE law.
pub struct Snapshots<'a> {
    leafs: &'a LeafReprs,
    layouts: &'a RecordLayouts,
}

impl<'a> Snapshots<'a> {
    /// Hold `leafs` + `layouts` as the type-side shape law's input.
    #[must_use]
    pub const fn new(leafs: &'a LeafReprs, layouts: &'a RecordLayouts) -> Self {
        Self { leafs, layouts }
    }
}

impl TypeShapes for Snapshots<'_> {
    fn leaf(&self, id: TypeId) -> Option<LeafRepr> {
        self.leafs.get(id)
    }

    fn record_layout(&self, id: TypeId) -> Option<Arc<RecordLayout>> {
        self.layouts.get(&id).map(Arc::clone)
    }
}

impl TypeShapes for Body {
    fn leaf(&self, id: TypeId) -> Option<LeafRepr> {
        self.leaf_reprs().get(id)
    }

    fn record_layout(&self, id: TypeId) -> Option<Arc<RecordLayout>> {
        self.record_layouts().get(&id).map(Arc::clone)
    }
}

impl FloorExprs for Body {
    fn kind(&self, id: ExprId) -> &ExprKind {
        &self.expr(id).kind
    }

    fn recorded_ty(&self, id: ExprId) -> Option<&Ty> {
        self.type_of(id)
    }

    fn list_id(&self) -> Option<TypeId> {
        Self::list_id(self)
    }
}

impl TypeShapes for BodyBuilder {
    fn leaf(&self, id: TypeId) -> Option<LeafRepr> {
        self.leaf_reprs().get(id)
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

    fn list_id(&self) -> Option<TypeId> {
        Self::list_id(self)
    }
}
