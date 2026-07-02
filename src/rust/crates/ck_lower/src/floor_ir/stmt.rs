//! The **statement tier** of the Floor IR — [`Stmt`] / [`StmtKind`] /
//! [`LetBinding`], split out of [`super`] (the node definitions) to keep the
//! IR file under the per-crate file-LoC cap (R3), mirroring
//! [`super::builder`].

use ck_hir::LocalId;
use ck_span::Span;

use super::ExprId;

/// One straight-line statement inside a [`BlockData`]. Statements are not
/// arena-indexed — only expressions carry an [`ExprId`]; a statement refers to
/// its expressions by id.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

/// The shape of a Floor IR block statement. Control flow never appears here —
/// it lives in the block [`Terminator`]s; a HIR statement outside the frame
/// (the raise-handling `catch`, an explicit `return` — non-local control, LC10)
/// lowers to [`StmtKind::Unsupported`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum StmtKind {
    /// `let <pattern> = <value>;` — bind the initializer's value word(s) into
    /// local slot(s) (R2a simple / R2c destructure). Also the pass's synthetic
    /// binds: a match scrutinee is evaluated once into a synthetic local here.
    Let {
        /// How the initializer's value binds.
        binding: LetBinding,
        /// The initializer expression.
        value: ExprId,
    },
    /// `<expr>;` — an expression evaluated for effect; its value is discarded.
    Expr(ExprId),
    /// A HIR statement form not yet lowered (the raise-handling `catch`, an
    /// explicit `return` — LC10 non-local control). Still spanned; codegen
    /// rejects it honestly.
    Unsupported,
}

/// How a [`StmtKind::Let`] binds its initializer's value — the codegen-facing
/// reduction of the front-end's irrefutable [`ck_hir::Pattern`] (R2c). Only the
/// shapes codegen runs are distinguished; a pattern outside this set lowers to
/// [`Simple`](LetBinding::Simple)`(None)`, which codegen rejects rather than
/// silently mis-binding. A record destructure no longer appears here: since
/// LC3 the pass desugars it into per-field [`ExprKind::Load`] binds.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum LetBinding {
    /// A simple identifier `let x = e` binds the local; a `_` wildcard (or any
    /// not-yet-lowered pattern) is `None` — codegen rejects it.
    Simple(Option<LocalId>),
    /// The pure `[..rest]` whole-list bind `let [..rest] = xs` — the one
    /// irrefutable list pattern (E0731). Since LC4 a list-*literal*
    /// initializer desugars in the pass (`rest` Simple-binds the buffer
    /// word), so this shape survives only for a non-literal initializer,
    /// which codegen rejects honestly (a list-valued local/param is deferred
    /// with the full list-value slice — unchanged behavior).
    RestList(LocalId),
    /// Destructure a two-word `String` value into its component words (LC4):
    /// `ptr` binds word 0, `len` binds word 1 — the pass's spelling of what
    /// codegen's local-slot map always was (a `String` local *is* two
    /// Cranelift values). The concat desugaring splits its operands this way
    /// so the length arithmetic and the copy loops read plain scalars.
    StrPair {
        /// Binds the content-pointer word.
        ptr: LocalId,
        /// Binds the byte-length word.
        len: LocalId,
    },
}
