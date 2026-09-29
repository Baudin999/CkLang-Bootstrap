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
use std::collections::{HashMap, HashSet};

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
define_id!(/// Handle to one `impl Trait<Type, …> { … }` block. Impls are anonymous
    /// (they do not enter the module symbol table); the handle keys the
    /// project-global coherence table the type checker builds in slice TY4.
    ImplId);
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

/// Declaration-level data for a `trait`. Mirrors [`TypeData`] — the name and
/// source link (the trait name token, the secondary-label target when an
/// `impl` of the trait conflicts). Trait *method* sets live in side-tables
/// grown by method-call sugar (`TY5`); the trait *field* set is collected
/// into [`Interner::trait_fields`] (the `TY4c` prerequisite). The interner
/// carries the symbol-table-level handle ([`TraitId`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TraitData {
    pub name: Symbol,
    pub span: Span,
}

/// Declaration-level data for one `record` body field, `trait` body field, or
/// actor `state` field — every `name: TypeExpr` slot the shared
/// `ck_syntax::RecordField` node projects. Records **only the name and source
/// link**; the field's *type* is lifted lazily at the type stage from the
/// declaration's CST ([`ck_syntax::RecordField::ty`]), mirroring the
/// `VariantInfo::payload_arity` precedent — item collection is one pass, so a
/// field's type annotation may name a declaration collected later, and
/// resolving it eagerly here would be unsound. The owning declaration's
/// field-id list ([`Interner::record_fields`] / [`Interner::trait_fields`])
/// fixes source order and the index the lazy type lift reads by.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FieldData {
    pub name: Symbol,
    pub span: Span,
    /// Whether the field declares a `= default` value (`records.md` · field
    /// defaults). Set by N1 from [`ck_syntax::RecordField::value`]. TY6's
    /// construction-completeness check reads it: a defaulted field omitted from
    /// a record literal is filled from its default, not reported as a missing
    /// field (`E0716`). The default *expression* itself is not stored here — it
    /// is lowered and type-checked through the span-keyed field-default body
    /// side-channel — only its presence, the one bit completeness needs.
    pub has_default: bool,
}

/// Declaration-level data for one `impl Trait<Type, …>` block: the trait it
/// implements, the implementing type (the first type argument — the receiver
/// the trait ranges over), and the source link (the `impl` header span, the
/// site an [`E0709`] duplicate-impl diagnostic points at). Built by the
/// coherence pass (`TY4a`); the `(trait, ty)` pair is the strict-orphan
/// coherence key (`docs/traits.md#strict-orphan-rule`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ImplData {
    pub trait_id: TraitId,
    pub ty: TypeId,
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
    traits: Vec<TraitData>,
    impls: Vec<ImplData>,
    fields: Vec<FieldData>,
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
    /// The **same-name-by-arity default** of a parameterized declaration: the
    /// literal args of its paired `type N = N<literal-args>` alias, keyed by
    /// `TypeId`, never by name. Methods + the law's story: [`arity`].
    arity_defaults: HashMap<TypeId, Vec<u64>>,
    /// Each module `const`'s folded compile-time scalar, keyed by [`ConstId`].
    /// Written once per closure by `ck_resolve::link_project`'s const fold;
    /// read by the type lift (a value slot spelled as a const name), by body
    /// lowering (a `while<…>` bound spelled as a const name) and by the
    /// driver's codegen-immediate fold. Absent = "not a compile-time number".
    /// Methods + the law's story: [`const_scalar`].
    const_values: HashMap<ConstId, ConstScalar>,
    /// Each field of a `const` RECORD whose initializer folds, keyed by the
    /// const and the field name: `measured.myfile` in `const measured: Sizes =
    /// Sizes { myfile: 68 }`. Same writer, same readers, same law as
    /// [`Self::const_values`] (methods in [`const_scalar`]).
    const_fields: HashMap<(ConstId, Symbol), ConstScalar>,
    /// A const's module-qualified name (`Project::measured`) → its handle, so
    /// a type-position value slot, which holds no module table, can read a
    /// qualified const. Written by the same fold.
    qualified_consts: HashMap<Symbol, ConstId>,
    /// A `record`'s body fields in source order, keyed by its [`TypeId`].
    /// Populated by N1 (the `TY4c` prerequisite); absent for a non-record type
    /// or a record with no fields. The type stage reads it for field-access
    /// typing and field-by-field auto-derive.
    record_fields: HashMap<TypeId, Vec<FieldId>>,
    /// The set of [`TypeId`]s that were declared as a `record` (via
    /// [`Self::register_record_fields`]) — **including fieldless records**,
    /// which [`Self::record_fields`] deliberately keeps out of its sparse map.
    /// This is the one interner fact that tells a legitimately-empty record
    /// apart from a `newtype` / `type` alias / bare nominal, so a consumer never
    /// has to infer "record-ness" from an empty field list. Read by
    /// [`Self::is_record`] (the arena-size layout uses it to avoid sizing an
    /// opaque nominal to a fabricated `0`).
    record_types: HashSet<TypeId>,
    /// A `newtype`'s named-tuple rep components in source order, keyed by its
    /// [`TypeId`]. Deliberately separate from [`Self::record_fields`] — the
    /// rep is the §2a *named tuple* (record-LIKE but sealed), not a record
    /// body. Full story: [`Interner::register_newtype_rep`].
    newtype_reps: HashMap<TypeId, Vec<FieldId>>,
    /// A **scalar-rep** `newtype`'s underlying scalar leaf, keyed by the
    /// newtype's own [`TypeId`] → the target leaf's [`TypeId`] (`newtype Handle =
    /// usize` → `usize`'s id; `newtype Money<c> = i64` → `i64`'s id). The
    /// scalar-shape twin of [`Self::newtype_reps`]: where a named-tuple rep stores
    /// its component fields, a scalar rep stores the one type its `.value` reads at
    /// and its `N(r)` constructs from — the ONE rep-type law, two rep shapes. Read
    /// by [`Interner::newtype_scalar_target`] so `v.value` on a scalar-rep newtype
    /// types as the scalar (the value IS the one word), never E0718.
    newtype_scalar_targets: HashMap<TypeId, TypeId>,
    /// A `trait`'s body fields in source order, keyed by its [`TraitId`].
    /// Populated by N1; absent for a method-only trait. The type stage reads it
    /// to type a trait-contributed field access (`e.hint` under `E is Error`).
    trait_fields: HashMap<TraitId, Vec<FieldId>>,
    /// The **head names** of the traits a type `composes`, in source order,
    /// keyed by its [`TypeId`] (`composes Timestamped` → `[Timestamped]`).
    /// Populated by N1; absent when the type composes nothing. Stored by name,
    /// not [`TraitId`]: a composed trait may be declared later in the single
    /// collection pass or imported, so name→handle resolution is deferred to
    /// `TY4c` (mirrors [`ParamKind::Value`] storing its type by name).
    composed_traits: HashMap<TypeId, Vec<Symbol>>,
    /// The **head names** of the other traits a `trait` `composes`, in source
    /// order, keyed by its [`TraitId`] (`trait Entity composes Identified` →
    /// `[Identified]`). Populated by N1; absent when the trait composes nothing.
    /// Stored by name like [`Self::composed_traits`] for the same single-pass
    /// reason; `TY4c` resolves each name against module scope and walks it to
    /// gather a trait's *transitively*-contributed field set.
    trait_composed_traits: HashMap<TraitId, Vec<Symbol>>,
    /// Per-leaf machine repr, keyed by the leaf `newtype`'s [`TypeId`]
    /// (`Floor.ck`'s scalar leaves). Populated by resolve when a
    /// `{ size, signed, float }` leaf declaration is collected. The type-level
    /// sibling of [`Self::data_info`]: a scalar is an opaque `Ty::Nominal` whose
    /// machine facts live here, read by the checker (width / int-vs-float) and
    /// settled down to codegen as the [`LeafReprs`] snapshot (the generic
    /// `(float, size)` → Cranelift-type law, `slice_primitives.md` Step 3).
    leaf_reprs: HashMap<TypeId, LeafRepr>,
    /// The **well-known scalar registry**: a scalar leaf's bare spelling
    /// (`"i8"`, `"Bool"`, `"Char"`) → its [`TypeId`], so a scalar reference at
    /// type position resolves to the declared leaf without a module-scope import
    /// (scalars are always in scope, like the old compiler-atom primitives).
    /// Populated alongside [`Self::leaf_reprs`]; read by the type lift.
    well_known_scalars: HashMap<Symbol, TypeId>,
    /// The **well-known value-type ids**: the [`TypeId`]s of the stdlib
    /// `newtype String<size>` and `newtype EmptyString`, bound ONCE at resolve
    /// from their declared names (the sanctioned name→id binding — the same
    /// literal→type binding the checker's `list_literal_nominal` uses, retired
    /// with the literals slice). Downstream — the checker, the driver's
    /// record-ABI resolver, and (threaded) `ck_lower` — recognize a `String` /
    /// `EmptyString` value by **id equality** here, never by a name-string probe
    /// (`plan_values_02.md` §5; owned debt #3, owner: literals slice). `None`
    /// until the roster declares the names.
    string_id: Option<TypeId>,
    empty_string_id: Option<TypeId>,
    /// The declared `List` `newtype`'s id, bound by the same sanctioned
    /// name→id rule as `string_id` above. `ck_lower` needs it for one reason:
    /// a list-typed **parameter** carries no literal to read its element shape
    /// off, so the shape comes from the TYPE — and a `List` nominal is only
    /// distinguishable from any other two-argument nominal (`Set<T, size>`, a
    /// user `newtype Pair<T, n>`) by this id. Recognizing it structurally would
    /// be a guess; recognizing it by name downstream is what the architecture
    /// rule `v6_stdlib_type_recognized_by_id_never_a_name_probe` forbids.
    list_id: Option<TypeId>,
    /// The **project-global nominal roster**: every declared top-level type's
    /// bare name → its canonical [`TypeId`], bound once at N1 collection
    /// (`ck_resolve::alloc_item`). It is the general form of the well-known
    /// `String` / `EmptyString` id bindings above (`plan_values_02.md` §5): the
    /// SAME sanctioned name→id resolution surface, extended from the two stdlib
    /// value types to every declared nominal, so a type declared in one unit
    /// (the floor's `record Region`) resolves to its ONE canonical `TypeId` from
    /// any referencing unit — never a second interning. Consulted by the type
    /// lift only AFTER the referencing module's own scope misses, so a
    /// same-module declaration always wins (first-declaration-wins across units,
    /// the floor loading first). Downstream stages key on the resulting
    /// [`TypeId`], never on this name.
    nominal_ids: HashMap<Symbol, TypeId>,
    /// The **project-global trait roster**: every declared `trait`'s bare name →
    /// its canonical [`TraitId`], bound once at N1 collection
    /// (`ck_resolve::alloc_item`). The trait-side sibling of [`Self::nominal_ids`]
    /// — traits, unlike types, have no cross-module scope fallback, so a type in
    /// one unit that `composes` a trait declared in another (`Types.ck`'s
    /// `String composes Equals`, `Equals` living in `Prelude.ck`) cannot resolve
    /// the trait through its own module scope. It answers the **existence**
    /// question the composes-names-a-trait check (E0750/E0753) consults — "does
    /// any unit declare a trait by this name?" ([`Self::trait_name_declared`]) —
    /// **and** it is the **binding fallback** the trait-reference resolver
    /// ([`Self::trait_id`]) consults after a per-module `scope.lookup` miss, so an
    /// `impl` head written in one unit binds a trait declared in another (an app
    /// module's `impl Add<Money<USD>, …>` over the Prelude's `Add`). Sound because
    /// trait names are project-globally unique (no shadowing — `docs/traits.md`
    /// strict-orphan rule; first-declaration-wins): at most one `TraitId` per name
    /// across the closure, so the fallback is unambiguous. A module that declares
    /// its own trait still binds it module-locally (`scope.lookup` wins first); the
    /// roster is consulted only on a miss.
    trait_ids: HashMap<Symbol, TraitId>,
    /// Every `impl` method's minted [`FnId`], keyed by its **method name-token
    /// span** (T-1b). Impls are anonymous, so their methods never enter a
    /// module symbol table; N1 collection mints one `FnId` per impl method here
    /// (the span is a stable, globally-unique key, the same discipline
    /// `slot_bodies` / `GenericStamps` use), so N3 body resolution, the
    /// signature lift, and driver discovery all reach the SAME `FnId` for an
    /// impl method by re-deriving its span from the CST. The `(ImplId, method)`
    /// call-site registry ([`Self::impl_method`]) is built from these later, in
    /// the coherence pass where the `ImplId` is born. Methods in [`crate::impls`].
    impl_method_fns: HashMap<Span, FnId>,
    /// The call-site registry: one impl method's minted [`FnId`] keyed by its
    /// owning `(ImplId, method Symbol)` (T-1b). Built in the coherence pass
    /// (where the `ImplId` is minted) by looking each method's `FnId` up in
    /// [`Self::impl_method_fns`]. A resolved `MethodCall` reaches its concrete
    /// body through it — the operand types select the `ImplId` (via
    /// `coherence.impl_of`), and this maps that to the method's `FnId` for a
    /// direct static `Call`. Mirrors `record_fields`; methods in [`crate::impls`].
    impl_method_registry: HashMap<(ImplId, Symbol), FnId>,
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

    /// The [`Symbol`] already interned for `text`, if any — the non-mutating
    /// read [`Self::intern`] fronts (a well-known-registry consult must not
    /// need `&mut`).
    #[must_use]
    pub fn symbol(&self, text: &str) -> Option<Symbol> {
        self.name_lookup.get(text).copied()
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

    /// Allocate a `trait` handle.
    ///
    /// # Panics
    /// Panics if the trait id space is exhausted (more than `u32::MAX`).
    #[must_use]
    pub fn alloc_trait(&mut self, data: TraitData) -> TraitId {
        TraitId(push(&mut self.traits, data))
    }

    /// Allocate an `impl` handle.
    ///
    /// # Panics
    /// Panics if the impl id space is exhausted (more than `u32::MAX`).
    #[must_use]
    pub fn alloc_impl(&mut self, data: ImplData) -> ImplId {
        ImplId(push(&mut self.impls, data))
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

    /// Every [`OpId`] whose name token is `span`: the handles the effect pass
    /// allocated for the one operation written there. More than one when the
    /// pass ran more than once over the same interner; the signature lift gives
    /// each the same signature.
    pub fn ops_named_at(&self, span: Span) -> impl Iterator<Item = OpId> + '_ {
        self.op_ids()
            .filter(move |id| self.op_data(*id).span == span)
    }

    /// Every [`OpId`] this interner allocated, in allocation order.
    pub fn op_ids(&self) -> impl Iterator<Item = OpId> + '_ {
        (0u32..).zip(&self.ops).map(|(i, _)| OpId(i))
    }

    /// The data behind a [`TraitId`].
    ///
    /// # Panics
    /// Panics if `id` was not produced by this interner.
    #[must_use]
    pub fn trait_data(&self, id: TraitId) -> &TraitData {
        &self.traits[id.0 as usize]
    }

    /// The data behind an [`ImplId`].
    ///
    /// # Panics
    /// Panics if `id` was not produced by this interner.
    #[must_use]
    pub fn impl_data(&self, id: ImplId) -> &ImplData {
        &self.impls[id.0 as usize]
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

    /// Every registered data-variant's own [`TypeId`] paired with its integer
    /// **discriminant** (tag): its 0-based index in the parent's
    /// declaration-order variant list. A bare (no-payload) variant value *is*
    /// this tag — a single word, no header
    /// (`docs/impl/memory-model/arenas.md`) — so the driver folds this into the
    /// `TypeId → tag` map codegen lowers a variant reference and variant `==`
    /// against (P2.3). Yields each `data` type's variants in declaration order;
    /// iteration order across types is unspecified (each pair is
    /// self-describing).
    pub fn variant_tags(&self) -> impl Iterator<Item = (TypeId, i64)> + '_ {
        self.data_info.values().flat_map(|info| {
            info.variants
                .iter()
                .enumerate()
                .map(|(index, v)| (v.type_id, i64::try_from(index).unwrap_or(i64::MAX)))
        })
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

    /// Every allocated [`TypeId`], in allocation order — for driver passes
    /// that build per-type fact tables (the LC10 raise facts).
    pub fn type_ids(&self) -> impl Iterator<Item = TypeId> + '_ {
        (0..self.types.len()).map(|i| TypeId(u32::try_from(i).unwrap_or(u32::MAX)))
    }

    // The field arena + per-owner field side-tables (the `TY4c` prerequisite)
    // live in `mod fields` so this file stays under the R3 line-count cap.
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

// ---- Owned expression HIR --------------------------------------------------
//
// The owned, lowered "how it will run" view of a body lives in [`expr`]; the
// CST plus the resolver's span-keyed side-tables remain the source-faithful
// "what we wrote" view the editor reads. See that module for the projection
// invariant (every node carries its source span).
mod expr;
pub use expr::{
    Arm, Body, BodyBuilder, Expr, ExprId, ExprKind, FieldInit, Lit, LogicOp, Pattern, PatternKind,
    Resolution, Stmt, StmtKind,
};

// The ONE decoder for a `String` literal's bytes — the single store of the floor
// escape table, shared by the type checker (which measures a literal to type and
// fit-gate it) and the lowering pass (which emits those same bytes). Housed
// beside [`Lit`], at the bottom of the crate graph, so neither stage can hold a
// private copy that drifts.
mod str_lit;
pub use str_lit::{decode_str_literal, str_literal_measure};

// The same-name-by-arity default-instantiation methods of [`Interner`]; housed
// beside the other side-table modules to keep this file under the R3 cap.
mod arity;

// The module-`const` value registry ([`ConstScalar`] + its [`Interner`]
// methods) — the one home of a const's folded compile-time scalar, so a size
// may be spelled by the `const` that computes it. Housed beside its table to
// keep this file under the R3 cap.
mod const_scalar;
pub use const_scalar::ConstScalar;

// The impl-method identity side-tables (`impl_method_fns` span→FnId +
// `impl_method_registry` (ImplId, method)→FnId) — the T-1b impl-body pipeline's
// FnId spine. Methods housed next to their tables to keep this file under the R3
// line-count cap.
mod impls;

// The field arena + per-owner field side-table methods of [`Interner`]; housed
// next to their tables to keep this file under the R3 line-count cap.
mod fields;

// The scalar-leaf machine repr ([`LeafRepr`]) + well-known-scalar registry
// methods of [`Interner`]; housed next to their tables to keep this file under
// the R3 line-count cap.
mod leaf;
pub use leaf::{LeafRepr, LeafReprs};

// The exact integer fold — the one integer arithmetic every compile-time
// evaluator runs, at a [`LeafRepr`], housed beside the repr it reads.
mod int_fold;
pub use int_fold::{
    Arity, IntOp, IntRefusal, convert, exact_int, fold_int, fold_neg, is_conversion,
};

// The per-module symbol-table surface (`ItemRef` / `SymbolEntry` /
// `ModuleScope` / `Conflict` / `Visibility`); split out to keep this file
// under the R3 line-count cap. Re-exported so consumers are unchanged.
mod scope;
pub use scope::{Conflict, ItemRef, ModuleScope, SymbolEntry, Visibility};

#[cfg(test)]
mod tests;
