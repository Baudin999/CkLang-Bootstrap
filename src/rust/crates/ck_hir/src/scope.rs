//! The per-module **symbol table** surface: what a top-level name refers to
//! ([`ItemRef`]), its structural visibility ([`Visibility`]), the table entry
//! ([`SymbolEntry`]), the duplicate-name conflict ([`Conflict`]), and the flat
//! map itself ([`ModuleScope`]).
//!
//! Split out of [`crate`]'s root so `lib.rs` stays under architectural rule
//! R3's file line-count cap — the same split as [`crate::fields`] /
//! [`crate::arity`] / [`crate::leaf`]. Everything here is re-exported from the
//! crate root, so consumers are unchanged.

use std::collections::HashMap;

use ck_span::Span;

use crate::{ActorId, ConstId, FnId, ModuleId, Symbol, TraitId, TypeId};

/// What a top-level name refers to. Grows with `Effect` as that resolution
/// slice lands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ItemRef {
    Module(ModuleId),
    Type(TypeId),
    Fn(FnId),
    Const(ConstId),
    /// A `trait Name { … }` declaration (slice `TY4a`). Traits are named items in
    /// the flat per-module namespace (a collision with another kind is E0304);
    /// `impl` blocks resolve their trait reference to this handle.
    Trait(TraitId),
    /// An `actor Name { … }` declaration (slice N8). Like other top-level
    /// items, actors are part of the flat per-module namespace and collide
    /// with same-named kinds under E0304.
    Actor(ActorId),
}

impl ItemRef {
    /// A human-readable kind word for diagnostics ("already declared as a …").
    #[must_use]
    pub const fn kind_str(self) -> &'static str {
        match self {
            ItemRef::Module(_) => "module",
            ItemRef::Type(_) => "type",
            ItemRef::Fn(_) => "function",
            ItemRef::Const(_) => "const",
            ItemRef::Actor(_) => "actor",
            ItemRef::Trait(_) => "trait",
        }
    }
}

/// Whether a declaration is visible outside its module. Visibility is purely
/// structural: a declaration is `Public` exactly when it appears in the
/// module's header (`.ckh`). There is no `pub` keyword.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Visibility {
    Public,
    Private,
}

/// One entry in a module's symbol table. A header declaration and its impl
/// counterpart merge into a single entry (`has_header` and `has_impl` both
/// set); N5 later checks their signatures agree.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SymbolEntry {
    pub name: Symbol,
    /// Span of the declaration's name token — the source link for diagnostics.
    pub name_span: Span,
    pub item: ItemRef,
    pub vis: Visibility,
    pub has_header: bool,
    pub has_impl: bool,
}

/// Returned by [`ModuleScope::insert`] when a name is already bound. Carries
/// the *existing* declaration's location and kind so the caller can render
/// `E0304` ("`name` is already declared as a `kind` at …").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Conflict {
    pub name: Symbol,
    pub existing_span: Span,
    pub existing_kind: &'static str,
}

/// A module's symbol table: a flat map from name to its single declaration.
/// Built before any body resolves, so intra-module forward references resolve.
#[derive(Debug)]
pub struct ModuleScope {
    module: ModuleId,
    entries: HashMap<Symbol, SymbolEntry>,
}

impl ModuleScope {
    /// An empty scope for `module`.
    #[must_use]
    pub fn new(module: ModuleId) -> Self {
        Self {
            module,
            entries: HashMap::new(),
        }
    }

    /// The module this scope belongs to.
    #[must_use]
    pub const fn module(&self) -> ModuleId {
        self.module
    }

    /// Look up a name in this module.
    #[must_use]
    pub fn lookup(&self, name: Symbol) -> Option<&SymbolEntry> {
        self.entries.get(&name)
    }

    /// Mutable lookup — used by the resolver to flip `has_impl` when merging a
    /// header declaration with its impl counterpart.
    #[must_use]
    pub fn lookup_mut(&mut self, name: Symbol) -> Option<&mut SymbolEntry> {
        self.entries.get_mut(&name)
    }

    /// Insert a new top-level declaration. Flat namespace: any name already
    /// bound is a duplicate, regardless of kind.
    ///
    /// # Errors
    /// Returns [`Conflict`] naming the existing declaration if `entry.name`
    /// is already bound in this module.
    pub fn insert(&mut self, entry: SymbolEntry) -> Result<(), Conflict> {
        if let Some(existing) = self.entries.get(&entry.name) {
            return Err(Conflict {
                name: entry.name,
                existing_span: existing.name_span,
                existing_kind: existing.item.kind_str(),
            });
        }
        self.entries.insert(entry.name, entry);
        Ok(())
    }

    /// Number of names bound in this module.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the scope binds no names.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
