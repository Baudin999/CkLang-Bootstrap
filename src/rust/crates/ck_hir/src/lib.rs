#![forbid(unsafe_code)]

//! Post-resolution HIR substrate: the handle interner and the per-module
//! symbol table that the name resolver (`ck_resolve`) builds into.
//!
//! Design: `docs/impl/resolution/N1-hir-symbol-table.md`. Two mechanisms live
//! here behind the one word "interner":
//!
//! - **String interning** — identifier text is deduplicated into [`Symbol`],
//!   so name comparisons are `u32` compares, not `str` compares.
//! - **Handle arenas** — each declaration gets a dense, stable id from a
//!   per-kind arena (`FnId`, `TypeId`, …). Equal handles compare in O(1).
//!
//! Two views of a program coexist, by design. The **CST** (`ck_syntax`) plus
//! the resolver's span-keyed side-tables are "what we wrote" — the
//! source-faithful, resilient view the editor consumes. The **owned HIR** here
//! is "how it will run" — the lowered view the type checker and runtime
//! consume. N1 landed the declaration-level substrate (the interner + symbol
//! table); the **owned expression HIR** ([`Expr`] / [`Stmt`] / [`Body`]) is
//! built by a dedicated lowering pass (`ck_resolve::lower`) that projects a
//! resolved body's CST into this tree — *not* during body resolution (N3),
//! which only records the span-keyed side-tables the editor reads.
//!
//! **Projection invariant:** every HIR node carries its source [`Span`]. A node
//! synthesized by a later desugaring pass inherits the span of the surface
//! construct it lowers from, so a type error, runtime panic, or failed assert
//! always points back at real source.
//!
//! Top-level names live in a **single flat namespace** per module: any name
//! declared twice — regardless of kind — is a duplicate (`E0304`). The same
//! text may not be both a type and a value, matching the language's
//! "no context-dependent disambiguation" rule.

use ck_span::Span;
use std::collections::HashMap;

/// Define an opaque-ish handle newtype. The inner `u32` is `pub` to match the
/// `ck_span` convention (`FileId`, `BytePos`); handles are produced by the
/// interner and compared by value.
macro_rules! define_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        // `Ord` orders handles by their dense allocation index — a stable,
        // deterministic key for ordered collections (e.g. the L5 dependency
        // graph's sorted adjacency), never a semantic ranking.
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
        pub struct $name(pub u32);
    };
}

define_id!(/// Interned identifier text; equal names share one `Symbol`.
    Symbol);
define_id!(/// Handle to a module (or provider module) declaration.
    ModuleId);
define_id!(/// Handle to a `record` or `data` type declaration.
    TypeId);
define_id!(/// Handle to a `trait` declaration.
    TraitId);
define_id!(/// Handle to a function declaration (module / actor / trait / impl).
    FnId);
define_id!(/// Handle to a `const` declaration.
    ConstId);
define_id!(/// Handle to a `record` or actor `state` field.
    FieldId);
define_id!(/// Handle to an `effect` declaration.
    EffectId);
define_id!(/// Handle to one operation of an effect; its data carries the parent `EffectId`.
    OpId);
define_id!(/// Handle to an `actor` declaration (slice N8). Actors share the module's
    /// flat top-level namespace (a duplicate fires E0304 like any other top-level
    /// kind), and own a per-actor item scope the resolver consults at lookup
    /// level 2 (`docs/impl/resolution/N8-actor-decl.md`).
    ActorId);
define_id!(/// Body-scoped binding handle: unique only within its owning body,
    /// never compared across bodies. Allocated per-body in slice N3, not here.
    LocalId);

/// Declaration-level data for a module. Grows as later slices add fields.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ModuleData {
    pub name: Symbol,
    pub span: Span,
}

/// Declaration-level data for a `record` / `data` type.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TypeData {
    pub name: Symbol,
    pub span: Span,
}

/// Declaration-level data for a function.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FnData {
    pub name: Symbol,
    pub span: Span,
    /// What kind of function this is. Ordinary `fn` is [`FnKind::Regular`];
    /// a top-level `test fn` (slice N7) carries [`FnKind::Test`] so the test
    /// runner can filter test fns out of the regular call graph and run them
    /// in test mode (`docs/impl/resolution/N7-test-decl.md`).
    pub kind: FnKind,
}

/// Discriminates an ordinary `fn` from a top-level `test fn`. Test fns share
/// the regular fn machinery (one signature, one body, one [`FnId`]) but are
/// run by the test harness, not the runtime. Slice N7.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FnKind {
    /// A regular `fn` declaration.
    Regular,
    /// A `test fn` declaration. Test fns participate in the flat top-level
    /// namespace (E0304 on duplicates) but the test runner reads this marker
    /// to decide which fns to execute.
    Test,
}

/// Declaration-level data for a `const`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ConstData {
    pub name: Symbol,
    pub span: Span,
}

/// Declaration-level data for an `effect`. `span` is the effect name token —
/// the source link the effect-uniqueness pass (N2) points an `E0501` at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EffectData {
    pub name: Symbol,
    pub span: Span,
}

/// Declaration-level data for one operation of an effect. Carries a back-
/// pointer to its parent `EffectId` (operations are allocated in one global
/// arena, not scoped within their effect — chosen for uniformity of equality,
/// `docs/impl/resolution/N1-hir-symbol-table.md`). `span` is the op name
/// token. Operation *signatures* (params / return) are not collected until
/// the type stage; N2 records only the name and source link.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OpData {
    pub name: Symbol,
    pub span: Span,
    pub effect: EffectId,
}

/// Declaration-level data for an `actor`. Mirrors [`FnData`] / [`TypeData`] —
/// just the name and source link. The actor's slot lists (state fields, root
/// consts, slot fns, the `test` body) live in side-tables built by the
/// resolver in slice N8 and grow as later stages need them; the interner
/// carries only the symbol-table-level handle ([`ActorId`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ActorData {
    pub name: Symbol,
    pub span: Span,
}

/// Per-data-type declaration index: the generic-parameter binder names (in
/// source order) and the variants. Built during N1 collection alongside the
/// parent's [`TypeId`]; queried by N4 (same-module variant access), the type
/// lift (data type → lowered union), and TY3 (variant-ref synth, variant
/// turbofish).
///
/// Variant collection is per the locked "data is sugar" rule
/// (`docs/impl/type-system/type-representation.md#data-is-tagging-not-a-subtype-lattice`):
/// each `data Maybe<T> { Some(T), None }` lowers to one record per variant
/// (`Maybe::Some<T>`, `Maybe::None`) plus a union over them. The variant's
/// own [`TypeId`] (allocated with the qualified name `Maybe::None`) is what
/// every nominal lookup compares; the parent's [`TypeId`] is the handle the
/// surface text `Maybe<Int>` refers to.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct DataInfo {
    /// Variants in source order. Each is a separate record reachable both
    /// directly (`Maybe::None`) and through the parent union (`Maybe<Int>`).
    ///
    /// Generic parameters are **not** stored here — they live in the uniform
    /// per-type [`Interner::generic_params`] table, which every type-declaration
    /// kind (`record` / `data` / `newtype` / `type`) populates the same way.
    pub variants: Vec<VariantInfo>,
}

/// One generic parameter of a type declaration, with its **kind**: a list
/// `<T, size: Size>` mixes an ordinary type parameter and a named lowercase
/// **value** parameter (Q4 lock — `docs/types.md`). The kind tells the type
/// lift whether a use-site argument is a type (`Int`) or a value (`12`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GenericParamDecl {
    pub name: Symbol,
    pub kind: ParamKind,
}

/// The kind of a [`GenericParamDecl`]. A value parameter's declared type is
/// stored by **name** (`Size`), not [`TypeId`]: item collection is a single
/// pass (the annotation may name a type allocated later), so resolution is
/// deferred to the type lift, which runs against the complete module scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamKind {
    /// An ordinary type parameter (`T`).
    Type,
    /// A named lowercase value parameter (`size: Size`); `ty` is its declared
    /// type's head name.
    Value { ty: Symbol },
}

/// One variant of a `data` declaration: its local name (`None` — the unqualified
/// identifier, the key N4 looks up under), its variant [`TypeId`] (allocated
/// with the qualified name `Maybe::None` for display), and its payload positional
/// types, lifted lazily by [`crate::Interner::resolve_variant_payload`] is *not*
/// here — payload lifts run at TY3 with the surrounding generic-param map and
/// are cached per variant in the type-stage. N1 records only the structural
/// signal that downstream needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VariantInfo {
    /// Unqualified variant name (the `None` in `Maybe::None`).
    pub name: Symbol,
    /// The variant's own [`TypeId`], allocated alongside the parent's. Equal
    /// `TypeId`s compare identical types; downstream stages never have to
    /// match the `(parent, name)` pair to know if two variant references
    /// name the same record.
    pub type_id: TypeId,
    /// Number of positional payload slots (`Some(T)` → 1, `None` → 0,
    /// `Auth { reason: String, attempts: u32 }` → its field count). The
    /// per-slot types are not collected here; the type lift reads them off
    /// the parent's CST at TY3 with the current generic-param map in scope.
    pub payload_arity: usize,
}

/// The interner: string dedup plus per-kind handle arenas.
///
/// Arenas exist for the handle kinds that have a declaration walk today
/// (module / type / fn / const / effect + op); the remaining id newtypes are
/// the shared vocabulary and gain arenas with their resolution slices (traits,
/// fields).
#[derive(Debug, Default)]
pub struct Interner {
    names: Vec<String>,
    name_lookup: HashMap<String, Symbol>,
    modules: Vec<ModuleData>,
    types: Vec<TypeData>,
    fns: Vec<FnData>,
    consts: Vec<ConstData>,
    effects: Vec<EffectData>,
    ops: Vec<OpData>,
    actors: Vec<ActorData>,
    /// Per-parent-type variant info, keyed by the parent's [`TypeId`].
    /// Absent for non-`data` types (a plain `record`) and for not-yet-collected
    /// `data` types; both cases mean "no variant flow."
    data_info: HashMap<TypeId, DataInfo>,
    /// Reverse map: a variant's own [`TypeId`] back to its parent's. Built
    /// alongside [`Self::data_info`] so the type lift can detect "this `Ty`
    /// names a variant" in one read without scanning the `data_info` arena.
    variant_parent: HashMap<TypeId, TypeId>,
    /// Per-type generic parameters (with kinds), keyed by [`TypeId`]. Populated
    /// by N1 for every type-declaration kind; the uniform home the type lift
    /// reads to instantiate both type and value arguments.
    type_params: HashMap<TypeId, Vec<GenericParamDecl>>,
}

impl Interner {
    /// A fresh, empty interner.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Intern identifier text, returning its [`Symbol`]. Equal text always
    /// returns the same handle.
    #[must_use]
    pub fn intern(&mut self, text: &str) -> Symbol {
        if let Some(&sym) = self.name_lookup.get(text) {
            return sym;
        }
        let sym = Symbol(push(&mut self.names, text.to_owned()));
        self.name_lookup.insert(text.to_owned(), sym);
        sym
    }

    /// The text behind a [`Symbol`].
    ///
    /// # Panics
    /// Panics if `sym` was not produced by this interner.
    #[must_use]
    pub fn resolve(&self, sym: Symbol) -> &str {
        &self.names[sym.0 as usize]
    }

    /// Allocate a module handle.
    ///
    /// # Panics
    /// Panics if the module id space is exhausted (more than `u32::MAX`).
    #[must_use]
    pub fn alloc_module(&mut self, data: ModuleData) -> ModuleId {
        ModuleId(push(&mut self.modules, data))
    }

    /// Allocate a type handle.
    ///
    /// # Panics
    /// Panics if the type id space is exhausted (more than `u32::MAX`).
    #[must_use]
    pub fn alloc_type(&mut self, data: TypeData) -> TypeId {
        TypeId(push(&mut self.types, data))
    }

    /// Allocate a function handle.
    ///
    /// # Panics
    /// Panics if the fn id space is exhausted (more than `u32::MAX`).
    #[must_use]
    pub fn alloc_fn(&mut self, data: FnData) -> FnId {
        FnId(push(&mut self.fns, data))
    }

    /// Allocate a `const` handle.
    ///
    /// # Panics
    /// Panics if the const id space is exhausted (more than `u32::MAX`).
    #[must_use]
    pub fn alloc_const(&mut self, data: ConstData) -> ConstId {
        ConstId(push(&mut self.consts, data))
    }

    /// Allocate an `effect` handle.
    ///
    /// # Panics
    /// Panics if the effect id space is exhausted (more than `u32::MAX`).
    #[must_use]
    pub fn alloc_effect(&mut self, data: EffectData) -> EffectId {
        EffectId(push(&mut self.effects, data))
    }

    /// Allocate an effect-operation handle.
    ///
    /// # Panics
    /// Panics if the op id space is exhausted (more than `u32::MAX`).
    #[must_use]
    pub fn alloc_op(&mut self, data: OpData) -> OpId {
        OpId(push(&mut self.ops, data))
    }

    /// Allocate an `actor` handle.
    ///
    /// # Panics
    /// Panics if the actor id space is exhausted (more than `u32::MAX`).
    #[must_use]
    pub fn alloc_actor(&mut self, data: ActorData) -> ActorId {
        ActorId(push(&mut self.actors, data))
    }

    /// The data behind a [`ModuleId`].
    ///
    /// # Panics
    /// Panics if `id` was not produced by this interner.
    #[must_use]
    pub fn module_data(&self, id: ModuleId) -> &ModuleData {
        &self.modules[id.0 as usize]
    }

    /// The data behind a [`TypeId`].
    ///
    /// # Panics
    /// Panics if `id` was not produced by this interner.
    #[must_use]
    pub fn type_data(&self, id: TypeId) -> &TypeData {
        &self.types[id.0 as usize]
    }

    /// The data behind a [`FnId`].
    ///
    /// # Panics
    /// Panics if `id` was not produced by this interner.
    #[must_use]
    pub fn fn_data(&self, id: FnId) -> &FnData {
        &self.fns[id.0 as usize]
    }

    /// The data behind a [`ConstId`].
    ///
    /// # Panics
    /// Panics if `id` was not produced by this interner.
    #[must_use]
    pub fn const_data(&self, id: ConstId) -> &ConstData {
        &self.consts[id.0 as usize]
    }

    /// The data behind an [`EffectId`].
    ///
    /// # Panics
    /// Panics if `id` was not produced by this interner.
    #[must_use]
    pub fn effect_data(&self, id: EffectId) -> &EffectData {
        &self.effects[id.0 as usize]
    }

    /// The data behind an [`OpId`].
    ///
    /// # Panics
    /// Panics if `id` was not produced by this interner.
    #[must_use]
    pub fn op_data(&self, id: OpId) -> &OpData {
        &self.ops[id.0 as usize]
    }

    /// The data behind an [`ActorId`].
    ///
    /// # Panics
    /// Panics if `id` was not produced by this interner.
    #[must_use]
    pub fn actor_data(&self, id: ActorId) -> &ActorData {
        &self.actors[id.0 as usize]
    }

    /// Register the variant set of a `data` declaration. `parent` is the
    /// declaration's [`TypeId`] (already allocated). Each variant's own
    /// `type_id` field must also be a fresh allocation; this method records
    /// the reverse parent lookup so the type lift can detect a variant `Ty`
    /// in one read.
    ///
    /// # Panics
    /// Panics if `parent` is already registered as a `data` parent — N1
    /// allocates one entry per declaration.
    pub fn register_data(&mut self, parent: TypeId, info: DataInfo) {
        for v in &info.variants {
            self.variant_parent.insert(v.type_id, parent);
        }
        let prev = self.data_info.insert(parent, info);
        assert!(
            prev.is_none(),
            "ck_hir: data type already registered for {parent:?}",
        );
    }

    /// The [`DataInfo`] registered for `parent`, if any. A `None` means the
    /// type is not a `data` declaration (so it has no variant flow) or was
    /// not collected — both treated the same downstream.
    #[must_use]
    pub fn data_info(&self, parent: TypeId) -> Option<&DataInfo> {
        self.data_info.get(&parent)
    }

    /// The parent [`TypeId`] of `variant`, if `variant` is a registered
    /// data-variant `TypeId`. The reverse map is built alongside
    /// [`Self::register_data`]; a `None` means `variant` is not a variant
    /// (a plain record, a not-yet-collected variant, or a non-type id used
    /// in error recovery).
    #[must_use]
    pub fn variant_parent(&self, variant: TypeId) -> Option<TypeId> {
        self.variant_parent.get(&variant).copied()
    }

    /// Register the generic parameters (with kinds) of a type declaration,
    /// once per generic type during N1 collection.
    ///
    /// # Panics
    /// Panics if `id` already has parameters registered (a double walk).
    pub fn register_type_params(&mut self, id: TypeId, params: Vec<GenericParamDecl>) {
        let prev = self.type_params.insert(id, params);
        assert!(prev.is_none(), "ck_hir: generic params already for {id:?}");
    }

    /// The generic parameters (with kinds) of `id`, in declaration order.
    /// Empty for a non-generic or uncollected type.
    #[must_use]
    pub fn generic_params(&self, id: TypeId) -> &[GenericParamDecl] {
        self.type_params.get(&id).map_or(&[], Vec::as_slice)
    }
}

/// Push `item` onto `arena` and return its dense index as a `u32`.
///
/// # Panics
/// Panics if the arena already holds `u32::MAX` items.
fn push<T>(arena: &mut Vec<T>, item: T) -> u32 {
    let raw = u32::try_from(arena.len()).expect("ck_hir: handle id space exhausted (> u32::MAX)");
    arena.push(item);
    raw
}

/// What a top-level name refers to. Grows with `Trait` / `Effect` as those
/// resolution slices land.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ItemRef {
    Module(ModuleId),
    Type(TypeId),
    Fn(FnId),
    Const(ConstId),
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

// ---- Owned expression HIR --------------------------------------------------
//
// The owned, lowered "how it will run" view of a body lives in [`expr`]; the
// CST plus the resolver's span-keyed side-tables remain the source-faithful
// "what we wrote" view the editor reads. See that module for the projection
// invariant (every node carries its source span).
mod expr;
pub use expr::{
    BinOp, Body, BodyBuilder, Expr, ExprId, ExprKind, Lit, Resolution, Stmt, StmtKind, UnOp,
};

#[cfg(test)]
mod tests {
    use super::*;
    use ck_span::{BytePos, FileId};

    fn span(start: u32, end: u32) -> Span {
        Span::new(FileId(0), BytePos(start), BytePos(end))
    }

    #[test]
    fn intern_dedups_equal_text() {
        let mut i = Interner::new();
        let a = i.intern("checkout");
        let b = i.intern("checkout");
        let c = i.intern("refund");
        assert_eq!(a, b, "equal text must share one Symbol");
        assert_ne!(a, c, "distinct text must get distinct Symbols");
        assert_eq!(i.resolve(a), "checkout");
        assert_eq!(i.resolve(c), "refund");
    }

    #[test]
    fn arenas_allocate_distinct_handles_and_round_trip() {
        let mut i = Interner::new();
        let f = i.intern("f");
        let g = i.intern("g");
        let f1 = i.alloc_fn(FnData {
            name: f,
            span: span(0, 1),
            kind: FnKind::Regular,
        });
        let f2 = i.alloc_fn(FnData {
            name: g,
            span: span(2, 3),
            kind: FnKind::Regular,
        });
        assert_ne!(f1, f2);
        assert_eq!(i.fn_data(f1).name, f);
        assert_eq!(i.fn_data(f2).span, span(2, 3));
    }

    #[test]
    fn effect_and_op_arenas_round_trip_with_back_pointer() {
        let mut i = Interner::new();
        let log = i.intern("Log");
        let eid = i.alloc_effect(EffectData {
            name: log,
            span: span(0, 3),
        });
        let info = i.intern("info");
        let oid = i.alloc_op(OpData {
            name: info,
            span: span(10, 14),
            effect: eid,
        });
        assert_eq!(i.effect_data(eid).name, log);
        assert_eq!(i.op_data(oid).name, info);
        assert_eq!(
            i.op_data(oid).effect,
            eid,
            "op carries its parent effect handle"
        );
    }

    #[test]
    fn scope_inserts_and_looks_up() {
        let mut i = Interner::new();
        let mname = i.intern("Orders");
        let m = i.alloc_module(ModuleData {
            name: mname,
            span: span(0, 6),
        });
        let name = i.intern("checkout");
        let fid = i.alloc_fn(FnData {
            name,
            span: span(10, 18),
            kind: FnKind::Regular,
        });
        let mut scope = ModuleScope::new(m);
        let entry = SymbolEntry {
            name,
            name_span: span(10, 18),
            item: ItemRef::Fn(fid),
            vis: Visibility::Public,
            has_header: true,
            has_impl: false,
        };
        assert!(scope.insert(entry).is_ok());
        assert_eq!(scope.len(), 1);
        assert_eq!(scope.lookup(name).expect("bound").item, ItemRef::Fn(fid));
    }

    #[test]
    fn duplicate_name_conflicts_regardless_of_kind() {
        // Flat namespace: a `type` and a `fn` sharing a name collide.
        let mut i = Interner::new();
        let mname = i.intern("M");
        let m = i.alloc_module(ModuleData {
            name: mname,
            span: span(0, 1),
        });
        let order = i.intern("Order");
        let tid = i.alloc_type(TypeData {
            name: order,
            span: span(0, 5),
        });
        let fid = i.alloc_fn(FnData {
            name: order,
            span: span(20, 25),
            kind: FnKind::Regular,
        });
        let mut scope = ModuleScope::new(m);
        scope
            .insert(SymbolEntry {
                name: order,
                name_span: span(0, 5),
                item: ItemRef::Type(tid),
                vis: Visibility::Public,
                has_header: true,
                has_impl: false,
            })
            .expect("first insert ok");
        let conflict = scope
            .insert(SymbolEntry {
                name: order,
                name_span: span(20, 25),
                item: ItemRef::Fn(fid),
                vis: Visibility::Private,
                has_header: false,
                has_impl: true,
            })
            .expect_err("second insert must conflict");
        assert_eq!(conflict.existing_kind, "type");
        assert_eq!(conflict.existing_span, span(0, 5));
    }

    #[test]
    fn header_impl_merge_flips_has_impl() {
        // The resolver merges a header declaration with its impl by name via
        // lookup_mut, not by re-inserting (which would conflict).
        let mut i = Interner::new();
        let mname = i.intern("M");
        let m = i.alloc_module(ModuleData {
            name: mname,
            span: span(0, 1),
        });
        let name = i.intern("checkout");
        let fid = i.alloc_fn(FnData {
            name,
            span: span(0, 8),
            kind: FnKind::Regular,
        });
        let mut scope = ModuleScope::new(m);
        scope
            .insert(SymbolEntry {
                name,
                name_span: span(0, 8),
                item: ItemRef::Fn(fid),
                vis: Visibility::Public,
                has_header: true,
                has_impl: false,
            })
            .expect("header insert ok");
        scope.lookup_mut(name).expect("present").has_impl = true;
        let merged = scope.lookup(name).expect("present");
        assert!(merged.has_header && merged.has_impl);
    }

    #[test]
    fn module_handle_is_retained() {
        let mut i = Interner::new();
        let mname = i.intern("M");
        let m = i.alloc_module(ModuleData {
            name: mname,
            span: span(0, 1),
        });
        let scope = ModuleScope::new(m);
        assert_eq!(scope.module(), m);
        assert!(scope.is_empty());
    }
}
