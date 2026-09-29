#![forbid(unsafe_code)]

//! Name resolution — the front-end stage that maps every identifier to a stable
//! handle and produces a name-resolved HIR (`docs/impl/resolution/README.md`).
//!
//! The stage is built as a cascade of slices, each in its own module here:
//!
//! - **N1 — collect** ([`collect_module`] / [`collect_file_decls`]): walk a
//!   module's top-level declarations into a flat [`ModuleScope`] (name → handle,
//!   interned through the project [`Interner`]) *before* any body resolves, so
//!   intra-module forward references are unrestricted. Diagnostic: **E0304**
//!   (duplicate top-level name).
//! - **N2 — effect uniqueness** ([`collect_project_effects`], [`effects`]): the
//!   front-loaded, project-global pass building the [`ProjectEffectTable`].
//!   Diagnostic: **E0501**.
//! - **L3–L5 — link** ([`link_project`], [`link`] + [`graph`]): pair each
//!   module's `.ckh`/`.ck` into one merged scope, table every module, and build
//!   the dependency [`ModuleGraph`]. Diagnostics: **E0602**, **E0601**.
//! - **N3 — bodies** ([`resolve_module_bodies`], [`bodies`]): resolve every
//!   function body and `const` initializer against the scope stack, assigning a
//!   `LocalId` to each binder. Diagnostics: **E0301**, **E0305**.
//! - **N4 — paths** ([`paths`]): resolve value-position qualified paths against
//!   the linked tables. Diagnostics: **E0302**, **E0303**, qualified **E0301**.
//! - **N5 — header/impl matching** ([`headers`]): cross-check each module's
//!   header against its impl. Diagnostics: **E0401**, **E0403**.
//! - **C2 — provider table** ([`collect_project_providers`], [`provider`]): the
//!   front-loaded, project-global pass building the [`ProviderTable`] (effect →
//!   the provider modules that `provide` it, each carrying its operation-name →
//!   implementing-`fn` map). The provider analogue of N2. Diagnostic: **E0502**.
//!   Call-site resolution (which provider wins) and provider signature coherence
//!   are deferred (C4 / a later slice).
//!
//! The remaining deferred walls — call-site provider/capability *resolution* and
//! method-call sugar — and the open type-position / data-variant axes are
//! tracked in the stage README; everything else above is complete.
//!
//! Cutting across the cascade, [`module_fns`] ([`fns`]) is the single answer to
//! "which functions does this module declare, and what is each one's `FnId`?" —
//! top-level, `test fn` and `impl` method alike, flat and origin-labelled. Every
//! pass above resolution enumerates through it rather than walking declarations
//! and re-deriving the identity rule; see that module for why.

mod bodies;
pub use bodies::{LocalData, Resolution, ResolvedBody, ResolvedModule, resolve_module_bodies};

mod const_values;
pub use const_values::{
    fold_arith, fold_arith_exact, fold_generic_value_expr, fold_prefix, read_int_text,
};

mod effects;
pub use effects::{ModuleSource, ProjectEffectTable, ProjectEffects, collect_project_effects};

mod effect_rows;
pub use effect_rows::collect_declared_rows;

mod field_defaults;

mod fns;
pub use fns::{FnOrigin, ModuleFn, module_fns};

mod graph;
pub use graph::ModuleGraph;

mod headers;

mod intrinsics;

mod link;
pub use link::{LinkedProject, ModuleFile, ProjectModuleTable, link_project};

mod lower;
pub use lower::{lower_body, lower_body_typed};

mod paths;

mod provider;
pub use provider::{
    ActorProviderRow, ProjectProviders, ProviderEntry, ProviderSource, ProviderTable,
    collect_project_providers,
};

mod same_name_alias;
use same_name_alias::{SelfAliasCandidate, reconcile_self_aliases};

mod test_blocks;
mod trait_call;
pub use test_blocks::{
    resolve_effect_mock_op_bodies, resolve_effect_mock_seed_bodies, resolve_effect_mock_state,
};

use ck_diag::Diagnostic;
use ck_hir::{
    Conflict, ConstData, DataInfo, FieldData, FieldId, FnData, FnKind, GenericParamDecl, Interner,
    ItemRef, ModuleData, ModuleScope, ParamKind, Symbol, SymbolEntry, TraitData, TypeData, TypeId,
    VariantInfo, Visibility,
};
use ck_span::Span;
use ck_syntax::{
    DataDecl, DeclHead, ModuleHeader, RecordField, SyntaxChild, SyntaxKind, SyntaxNode, TypeParam,
    TypeRef,
};

/// The result of collecting one module: its symbol table plus any diagnostics
/// raised while building it. The module's own handle is reachable via
/// [`ModuleScope::module`].
#[derive(Debug)]
pub struct CollectedModule {
    pub scope: ModuleScope,
    pub diagnostics: Vec<Diagnostic>,
}

/// Which file of a two-file module a set of declarations comes from: public
/// surface in `Name.ckh`, bodies and privates in `Name.ck`. Single-file modules
/// (and the v0 fixtures N1 was first exercised on) are [`FileRole::Impl`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileRole {
    /// A `.ckh` header — its declarations are the module's public API.
    Header,
    /// A `.ck` impl — declarations merge onto their header counterpart
    /// (flipping `has_impl`) or, lacking one, enter the module as private.
    Impl,
    /// The entry `project.ck`, module `Project`: its own header, all public.
    Manifest,
}

/// Collect a single-file module's top-level declarations into a [`ModuleScope`].
///
/// `root` is the parse tree's `SourceFile`; `src` is the text its spans index
/// into; `interner` is the project-global handle interner the module's names
/// and declarations are allocated through. Treats the file as an impl
/// ([`FileRole::Impl`]) — its declarations are module-private, the shape the
/// v0 fixtures and N1 unit tests use until the [linker](link) pairs a header.
#[must_use]
pub fn collect_module(root: &SyntaxNode, src: &str, interner: &mut Interner) -> CollectedModule {
    let (name, span) = module_name(root, src, interner);
    let module = interner.alloc_module(ModuleData { name, span });
    let mut scope = ModuleScope::new(module);
    let mut diagnostics = Vec::new();
    collect_file_decls(
        &mut scope,
        root,
        src,
        FileRole::Impl,
        interner,
        &mut diagnostics,
    );
    CollectedModule { scope, diagnostics }
}

/// Fold one file's top-level declarations into `scope` under `role`.
///
/// A **header** declaration enters public (`has_header`, no impl yet). An
/// **impl** declaration with a matching header entry *merges* — it flips that
/// entry's `has_impl` and reuses its handle (the signature and its body are one
/// logical declaration); lacking a header counterpart it enters module-private.
/// A name declared twice from the *same* file is a duplicate → **E0304** naming
/// both. (`has_impl` doubles as the "already bodied" marker, so a second impl
/// declaration of one name conflicts rather than re-merging.)
///
/// One same-name pair is NOT a duplicate: the **same-name-by-arity law**
/// (root `Types.ck` locked rule, owner 2026-07-11) — a `type N =
/// N<literal-args>` alias declared beside a parameterized declaration of `N`.
/// Such an alias is set aside during the walk and reconciled after it
/// ([`reconcile_self_aliases`]), so the pair works in either declaration
/// order (intra-module forward references are unrestricted).
pub(crate) fn collect_file_decls(
    scope: &mut ModuleScope,
    root: &SyntaxNode,
    src: &str,
    role: FileRole,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut self_aliases: Vec<SelfAliasCandidate> = Vec::new();
    for node in child_nodes(root) {
        let Some(head) = DeclHead::from_node(node) else {
            continue;
        };
        // An anonymous `impl`: its methods join the `FnId` spine, minted here.
        if let DeclHead::Impl(impl_decl) = &head {
            fns::collect_impl_method_fns(*impl_decl, src, interner);
            continue;
        }
        // A malformed declaration (no name token) was already diagnosed by the
        // parser; skip it rather than cascade a second error.
        let Some(name_tok) = head.name() else {
            continue;
        };
        let sym = interner.intern(name_tok.text(src));
        // The arity-law candidate: `type N = N<literal-args>`. It never merges
        // with a header entry and never inserts directly — it pairs after the
        // walk, against whatever declaration of `N` the scope then carries.
        let self_alias = match &head {
            DeclHead::TypeAlias(d) => {
                SelfAliasCandidate::target_literal_args(*d, name_tok.text(src), src)
            }
            _ => None,
        };
        // An impl declaration whose header counterpart is present (in scope but
        // not yet bodied) provides that declaration's body: merge, don't insert.
        let is_merge = self_alias.is_none()
            && role == FileRole::Impl
            && matches!(scope.lookup(sym), Some(e) if !e.has_impl);
        if is_merge {
            if let Some(entry) = scope.lookup_mut(sym) {
                entry.has_impl = true;
            }
            continue;
        }
        let (vis, has_header, has_impl) = match role {
            FileRole::Header => (Visibility::Public, true, false),
            FileRole::Impl => (Visibility::Private, false, true),
            FileRole::Manifest => (Visibility::Public, true, true),
        };
        let item = alloc_item(&head, sym, name_tok.span, src, interner);
        // The MODULE-QUALIFIED roster row (`Mod::Type` → id), beside the bare
        // one `alloc_item` registered: the cross-unit type lift's 2-segment
        // fallback consults the qualified key FIRST, so a bare-name collision
        // across units (an app `Model::Address` vs the floor's `Address`)
        // resolves to the module the path actually names — never
        // first-declaration-wins on the bare leaf.
        if let ItemRef::Type(id) = item {
            let module_name = interner.module_data(scope.module()).name;
            let qualified = format!("{}::{}", interner.resolve(module_name), name_tok.text(src));
            let qsym = interner.intern(&qualified);
            interner.register_nominal_id(qsym, id);
        }
        let entry = SymbolEntry {
            name: sym,
            name_span: name_tok.span,
            item,
            vis,
            has_header,
            has_impl,
        };
        if let Some((args, target_span)) = self_alias {
            self_aliases.push(SelfAliasCandidate {
                entry,
                args,
                target_span,
            });
            continue;
        }
        if let Err(conflict) = scope.insert(entry) {
            diagnostics.push(duplicate_decl(&conflict, name_tok.span, interner));
        }
    }
    reconcile_self_aliases(scope, self_aliases, interner, diagnostics);
}

/// Find the module's name from its `mod Name` header. A file whose header is
/// missing or unnamed (the parser already diagnosed it) gets the empty name;
/// the module handle still allocates so collection proceeds.
pub(crate) fn module_name(root: &SyntaxNode, src: &str, interner: &mut Interner) -> (Symbol, Span) {
    for node in child_nodes(root) {
        if let Some(header) = ModuleHeader::from_node(node) {
            return match header.name() {
                Some(tok) => (interner.intern(tok.text(src)), tok.span),
                None => (interner.intern(""), node.span),
            };
        }
    }
    (interner.intern(""), root.span)
}

/// Allocate the handle for a declaration and wrap it as an [`ItemRef`].
/// `record` and `data` are both types; `fn` and `const` get their own arenas.
/// A `test fn` (slice N7) allocates as an ordinary [`FnId`] with
/// [`FnKind::Test`] — test fns share the regular fn machinery and the flat
/// top-level namespace, only the marker distinguishes them. An `actor`
/// (slice N8) allocates an [`ck_hir::ActorId`].
///
/// A `data` declaration additionally walks its variants: each gets its own
/// fresh [`TypeId`] (allocated with the qualified name `Parent::Variant` so
/// diagnostic display reads `Maybe::None`, not just `None`), and the parent's
/// [`DataInfo`] is registered on the interner so the type lift and N4 path
/// resolver can reach the variant set in one read. `record` declarations need
/// no variant collection — they have one shape, no tag set.
fn alloc_item(
    head: &DeclHead,
    name: Symbol,
    span: Span,
    src: &str,
    interner: &mut Interner,
) -> ItemRef {
    match head {
        // A `record` allocates its `TypeId`, then registers — uniformly with
        // the other type-declaration kinds — its generic parameters, its body
        // field set (one `FieldId` per `name: TypeExpr` slot), and the head
        // names of the traits it `composes` (the `TY4c` prerequisite). Field
        // *types* and composed-trait *handles* are lifted lazily at the type
        // stage; N1 records only names + source links (single-pass-safe).
        DeclHead::Record(d) => ItemRef::Type(alloc_record(*d, name, span, src, interner)),
        DeclHead::Data(d) => {
            let id = alloc_data_type(*d, name, span, src, interner);
            interner.register_nominal_id(name, id);
            ItemRef::Type(id)
        }
        DeclHead::Newtype(d) => {
            let id = alloc_newtype(*d, name, span, src, interner);
            interner.register_nominal_id(name, id);
            ItemRef::Type(id)
        }
        DeclHead::TypeAlias(d) => {
            // `type` lowers to a `TypeId` + namespace entry so the name
            // resolves and dedups (E0304). Its generic parameters are
            // recorded uniformly.
            let id = interner.alloc_type(TypeData { name, span });
            register_generic_params(id, d.generic_params(), src, interner);
            register_scalar_alias(*d, name, src, interner);
            interner.register_nominal_id(name, id);
            ItemRef::Type(id)
        }
        DeclHead::Fn(_) => ItemRef::Fn(interner.alloc_fn(FnData {
            name,
            span,
            kind: FnKind::Regular,
        })),
        DeclHead::Test(_) => ItemRef::Fn(interner.alloc_fn(FnData {
            name,
            span,
            kind: FnKind::Test,
        })),
        DeclHead::Const(_) => ItemRef::Const(interner.alloc_const(ConstData { name, span })),
        // An `actor` names its §2a record type (`plan_actor_state.md` §2a —
        // the desugar expands the block at load, so an `ActorDecl` reaching N1
        // is an undesugared page, e.g. a direct single-file parse). It takes a
        // plain type slot so the name still dedups (E0304) and resolves; its
        // fields exist only on the desugared page.
        DeclHead::Actor(_) => {
            let id = interner.alloc_type(TypeData { name, span });
            interner.register_nominal_id(name, id);
            ItemRef::Type(id)
        }
        // A `trait` is a named top-level item (slice `TY4a`): it collects into the
        // flat namespace like any other kind and collides under E0304. Its body
        // field set is collected the same way a record's is (the `TY4c`
        // prerequisite); method signatures stay deferred to `TY5`.
        DeclHead::Trait(d) => {
            let id = interner.alloc_trait(TraitData { name, span });
            // Project-global trait roster (existence probe for E0750): a trait's
            // name is reachable across the closure even though its `TraitId` is
            // not bound in any other module's scope. First-declaration-wins.
            interner.register_trait_id(name, id);
            let fields = collect_fields(d.fields(), src, interner);
            interner.register_trait_fields(id, fields);
            // A trait may itself `composes` other field-bearing traits; record
            // the head names (resolved + walked transitively by `TY4c`) so a
            // type composing this trait inherits the composed traits' fields.
            let composed: Vec<Symbol> = d
                .composed_traits()
                .map(|t| interner.intern(t.text(src)))
                .collect();
            interner.register_trait_composed_traits(id, composed);
            ItemRef::Trait(id)
        }
        // An `impl` is anonymous — `DeclHead::name()` returns `None`, so the
        // collect walk skips it before reaching `alloc_item`. It never gets here.
        DeclHead::Impl(_) => {
            unreachable!("impl declarations have no name and are skipped before allocation")
        }
    }
}

/// The ONE generic alias-transparency law (`slice_primitives`): an alias whose
/// target spelling is a registered well-known scalar (`type Int = i64`, `type
/// usize = u64`, `type Size = usize`) is itself a well-known spelling OF THAT
/// LEAF — the alias name resolves to the target leaf's `TypeId` everywhere, so
/// the alias is fully transparent (`Int` IS `i64`). No per-name arm: any
/// alias-to-a-leaf registers, chains included (the target was registered by
/// the time this declaration collects — the floor loads first). Transparent
/// substitution of *non-scalar* alias targets is still the documented
/// follow-up (it needs the lift to reach the target's `TypeRef` in the
/// alias's own module scope).
pub(crate) fn register_scalar_alias(
    d: ck_syntax::TypeAliasDecl<'_>,
    name: Symbol,
    src: &str,
    interner: &mut Interner,
) {
    if let Some(head) = d.target().and_then(|t| single_type_head(t, src)) {
        let head_sym = interner.intern(head);
        if let Some(leaf) = interner.well_known_scalar(head_sym) {
            interner.register_well_known_alias(name, leaf);
        }
    }
}

/// The single bare head identifier of a non-union, non-tuple [`TypeRef`] —
/// the `i64` in `type Int = i64`. `None` for a union, a tuple, a qualified
/// path (`Mod::Type`), a generic head, or a malformed node. Feeds the
/// alias-transparency law above: only a bare single-name target can name a
/// well-known scalar.
fn single_type_head<'a>(target: TypeRef<'a>, src: &'a str) -> Option<&'a str> {
    if target.is_union() || target.is_tuple() {
        return None;
    }
    let node = target.node();
    // A generic-argument list means the head is not a bare leaf spelling.
    if node
        .children
        .iter()
        .any(|c| matches!(c, SyntaxChild::Node(n) if n.kind == SyntaxKind::GenericArgs))
    {
        return None;
    }
    let path = node.children.iter().find_map(|c| match c {
        SyntaxChild::Node(n) if n.kind == SyntaxKind::TypePath => Some(n.as_ref()),
        _ => None,
    })?;
    let mut idents = path.children.iter().filter_map(|c| match c {
        SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => {
            Some(&src[t.span.start.to_usize()..t.span.end.to_usize()])
        }
        _ => None,
    });
    let head = idents.next()?;
    // A multi-segment path (`Net::Tcp`) is not a bare spelling.
    idents.next().is_none().then_some(head)
}

/// Allocate a `record`'s [`TypeId`], then register — uniformly with the other
/// type-declaration kinds — its generic parameters, its body field set (one
/// [`FieldId`] per `name: TypeExpr` slot), the head names of the traits it
/// `composes` (the `TY4c` prerequisite), and its bare name in the project-global
/// nominal roster. Field *types* and composed-trait *handles* are lifted lazily
/// at the type stage; N1 records only names + source links (single-pass-safe).
fn alloc_record(
    decl: ck_syntax::RecordDecl<'_>,
    name: Symbol,
    span: Span,
    src: &str,
    interner: &mut Interner,
) -> TypeId {
    let id = interner.alloc_type(TypeData { name, span });
    register_generic_params(id, decl.generic_params(), src, interner);
    let fields = collect_fields(decl.fields(), src, interner);
    interner.register_record_fields(id, fields);
    let composed: Vec<Symbol> = decl
        .composed_traits()
        .map(|t| interner.intern(t.text(src)))
        .collect();
    interner.register_composed_traits(id, composed);
    interner.register_nominal_id(name, id);
    id
}

/// Allocate a `newtype`'s [`TypeId`] and register its generic parameters, the
/// head names of the traits it `composes` (into the same [`TypeId`]-keyed
/// table a `record` / `data` uses, resolved lazily at the type stage), and its
/// **named-tuple representation** components, if it declares one (`newtype
/// String<size: Size> = (| position: usize, len: usize |)` — one [`FieldId`]
/// per labeled component, the named shape of `plan_values_02` §2a, component
/// types lifted lazily exactly like record fields). A **scalar leaf**
/// (`Floor.ck`'s `newtype i8 { size, signed, float }`) additionally records
/// its machine repr + bare spelling in the interner's leaf registry, so a
/// scalar reference resolves to this declared leaf (well-known-scalar law) and
/// codegen derives its Cranelift type by the generic `(float, size)` function
/// — never by name.
fn alloc_newtype(
    decl: ck_syntax::NewtypeDecl<'_>,
    name: Symbol,
    span: Span,
    src: &str,
    interner: &mut Interner,
) -> ck_hir::TypeId {
    let id = interner.alloc_type(TypeData { name, span });
    // Bind the well-known `String` id from its declared name — the one
    // sanctioned name→id binding (`plan_values_02.md` §5; owned debt #3). The
    // parameterized `newtype String<size>` owns the id; the same-name
    // `type String = String<64>` alias resolves through it.
    if interner.resolve(name) == "String" {
        interner.register_string_id(id);
    }
    // Same rule, same reason, for `List`: a list-typed parameter's element
    // shape is read off its TYPE (there is no literal to read it off), and the
    // pass may only recognize the nominal by id.
    if interner.resolve(name) == "List" {
        interner.register_list_id(id);
    }
    // And for `EmptyString`: `""` names no type, so synthesis reaches it by id.
    // It spells `String`'s own descriptor, so it is a `newtype` and binds here.
    if interner.resolve(name) == "EmptyString" {
        interner.register_empty_string_id(id);
    }
    register_generic_params(id, decl.generic_params(), src, interner);
    let composed: Vec<Symbol> = decl
        .composed_traits()
        .map(|t| interner.intern(t.text(src)))
        .collect();
    interner.register_composed_traits(id, composed);
    if let Some(rep) = decl.rep() {
        let components: Vec<FieldId> = rep
            .tuple_labeled_components()
            .into_iter()
            .filter_map(|(label, _)| label)
            .map(|name_tok| {
                let name = interner.intern(name_tok.text(src));
                interner.alloc_field(FieldData {
                    name,
                    span: name_tok.span,
                    has_default: false,
                })
            })
            .collect();
        interner.register_newtype_rep(id, components);
    }
    if decl.is_leaf()
        && let (Some(size), Some(signed), Some(float)) = (
            decl.leaf_size(src),
            decl.leaf_signed(src),
            decl.leaf_float(src),
        )
    {
        interner.register_leaf(
            id,
            name,
            ck_hir::LeafRepr {
                size,
                signed,
                float,
            },
        );
    } else if decl.rep().is_none()
        && let Some(head) = decl.alias_target().and_then(|t| single_type_head(t, src))
        && let head_sym = interner.intern(head)
        && let Some(leaf) = interner.well_known_scalar(head_sym)
        && let Some(repr) = interner.leaf_repr(leaf)
    {
        // A `newtype`-over-a-scalar (`Handle = usize`, `Celsius = f64`) reaches
        // the machine as its underlying scalar leaf (`plan_values_02.md` §4a):
        // record its rep under its own `TypeId` so the value-type layout law
        // classifies it as one scalar word (a Handle-typed record/tuple FIELD
        // then contributes its word, never an unresolved `None`). It stays a
        // distinct nominal — no well-known-scalar *name* is added. Excludes the
        // named-tuple reps (`rep().is_some()`, e.g. `String`) and machine leaves
        // (the `if` arm above); the target leaf is registered first (the floor
        // loads its scalar leaves + `usize` alias before these newtypes).
        interner.register_newtype_scalar_repr(id, leaf, repr);
    }
    id
}

/// Allocate the parent [`TypeId`] for a `data` declaration, then walk its
/// generic-param list and variants. Each variant gets its own [`TypeId`]
/// with a qualified name (`Maybe::None`) so diagnostic display reads the
/// fully-qualified form without a join step at every render site. The
/// parent's [`DataInfo`] is registered on the interner; the reverse
/// variant→parent map is built alongside ([`Interner::register_data`]).
fn alloc_data_type(
    decl: DataDecl<'_>,
    name: Symbol,
    span: Span,
    src: &str,
    interner: &mut Interner,
) -> TypeId {
    let parent = interner.alloc_type(TypeData { name, span });
    register_generic_params(parent, decl.generic_params(), src, interner);
    // A `data … composes Equals` / `composes Hash` auto-derives over each
    // variant payload (`TY4c`); record the composed-trait head names on the
    // parent `TypeId`, the same table a `record`'s `composes` uses.
    let composed: Vec<Symbol> = decl
        .composed_traits()
        .map(|t| interner.intern(t.text(src)))
        .collect();
    interner.register_composed_traits(parent, composed);
    let parent_text = interner.resolve(name).to_owned();
    let mut variants: Vec<VariantInfo> = Vec::new();
    for variant in decl.variants() {
        let Some(var_name) = variant.name() else {
            continue;
        };
        let local_text = var_name.text(src);
        let local_sym = interner.intern(local_text);
        let qualified = format!("{parent_text}::{local_text}");
        let qualified_sym = interner.intern(&qualified);
        let variant_id = interner.alloc_type(TypeData {
            name: qualified_sym,
            span: var_name.span,
        });
        variants.push(VariantInfo {
            name: local_sym,
            type_id: variant_id,
            payload_arity: variant.payload_arity(),
        });
    }
    interner.register_data(parent, DataInfo { variants });
    parent
}

/// Lower a type declaration's [`TypeParam`]s into [`GenericParamDecl`]s and
/// register them under `id`. A bare binder is a type parameter; an annotated
/// binder (`size: Size`) is a value parameter carrying its declared type's head
/// name (resolved later by the type lift). Registers nothing for a non-generic
/// declaration so the `generic_params` table stays sparse.
fn register_generic_params(
    id: TypeId,
    params: Vec<TypeParam<'_>>,
    src: &str,
    interner: &mut Interner,
) {
    if params.is_empty() {
        return;
    }
    let decls: Vec<GenericParamDecl> = params
        .into_iter()
        .map(|p| {
            let name = interner.intern(p.name().text(src));
            let kind = match p.annotation_head() {
                Some(head) => ParamKind::Value {
                    ty: interner.intern(head.text(src)),
                },
                None => ParamKind::Type,
            };
            GenericParamDecl { name, kind }
        })
        .collect();
    interner.register_type_params(id, decls);
}

/// Collect a declaration's `name: TypeExpr` body fields into freshly-allocated
/// [`FieldId`]s, in source order — the shared walk a `record` and a `trait`
/// both use (both project their fields as `ck_syntax::RecordField`). Only the
/// field's name and source span are recorded; its **type** is lifted lazily at
/// the type stage from the CST, mirroring `VariantInfo::payload_arity` —
/// collection is one pass, so a field's type annotation may name a declaration
/// allocated later. A malformed field with no name token (the parser already
/// emitted E0018 / E0019) is skipped, the way variant collection skips an
/// unnamed variant.
fn collect_fields<'a>(
    fields: impl Iterator<Item = RecordField<'a>>,
    src: &str,
    interner: &mut Interner,
) -> Vec<FieldId> {
    fields
        .filter_map(|f| f.name().map(|name_tok| (name_tok, f.value().is_some())))
        .map(|(name_tok, has_default)| {
            let name = interner.intern(name_tok.text(src));
            interner.alloc_field(FieldData {
                name,
                span: name_tok.span,
                has_default,
            })
        })
        .collect()
}

/// Build the E0304 diagnostic: a primary error on the duplicate declaration
/// plus a "first declared here" label on the original.
pub(crate) fn duplicate_decl(
    conflict: &Conflict,
    duplicate_span: Span,
    interner: &Interner,
) -> Diagnostic {
    let name = interner.resolve(conflict.name);
    Diagnostic::error(
        "E0304",
        format!("duplicate top-level declaration `{name}`"),
        duplicate_span,
    )
    .with_label(
        conflict.existing_span,
        format!(
            "`{name}` first declared here as a {kind}",
            kind = conflict.existing_kind
        ),
    )
}

/// The direct node children of `node`, skipping terminal tokens (trivia,
/// keywords, punctuation).
pub(crate) fn child_nodes(node: &SyntaxNode) -> impl Iterator<Item = &SyntaxNode> {
    node.children.iter().filter_map(|child| match child {
        SyntaxChild::Node(n) => Some(n.as_ref()),
        SyntaxChild::Token(_) => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;

    fn collect(src: &str) -> (CollectedModule, Interner) {
        let file = FileId(0);
        let parsed = parse(file, lex(file, src));
        let mut interner = Interner::new();
        let collected = collect_module(&parsed.tree, src, &mut interner);
        (collected, interner)
    }

    #[test]
    fn collects_each_decl_kind_into_one_flat_scope() {
        let src =
            "mod M\n\nrecord R { x: Int }\n\ndata D { A, B }\n\nconst K: Int = 1;\n\nfn f() {}\n";
        let (collected, mut interner) = collect(src);

        assert!(
            collected.diagnostics.is_empty(),
            "clean module: {:?}",
            collected.diagnostics
        );
        assert_eq!(
            collected.scope.len(),
            4,
            "R, D, K, f — header is not an entry"
        );

        let item_of = |interner: &mut Interner, name: &str| {
            collected
                .scope
                .lookup(interner.intern(name))
                .map(|e| e.item)
        };
        assert!(matches!(
            item_of(&mut interner, "R"),
            Some(ItemRef::Type(_))
        ));
        assert!(matches!(
            item_of(&mut interner, "D"),
            Some(ItemRef::Type(_))
        ));
        assert!(matches!(
            item_of(&mut interner, "K"),
            Some(ItemRef::Const(_))
        ));
        assert!(matches!(item_of(&mut interner, "f"), Some(ItemRef::Fn(_))));
    }

    #[test]
    fn duplicate_top_level_name_fires_e0304_naming_both() {
        // A `record` and a `const` sharing a name: flat namespace, so the
        // second collides regardless of kind.
        let src = "mod M\n\nrecord Thing { x: Int }\n\nconst Thing: Int = 1;\n";
        let (collected, _) = collect(src);

        assert_eq!(collected.diagnostics.len(), 1);
        let diag = &collected.diagnostics[0];
        assert_eq!(diag.code, "E0304");
        assert_eq!(diag.labels.len(), 1, "names the original location");
        // Primary points at the duplicate (the const), label at the original
        // (the record), which therefore comes earlier in the source.
        assert!(diag.labels[0].span.start < diag.span.start);

        let rendered = ck_diag::render_file(
            std::slice::from_ref(diag),
            "/src/M.ck",
            src,
            ck_diag::Style::Plain,
        );
        assert!(
            rendered.contains("duplicate top-level declaration `Thing`"),
            "{rendered}"
        );
        assert!(
            rendered.contains("`Thing` first declared here as a type"),
            "{rendered}"
        );
    }

    #[test]
    fn malformed_decl_without_name_is_skipped_not_cascaded() {
        // `fn` with no name — the parser emits its own diagnostic; the
        // resolver must neither panic nor add a spurious one.
        let src = "mod M\n\nfn () {}\n";
        let (collected, _) = collect(src);
        assert!(collected.diagnostics.is_empty());
        assert_eq!(collected.scope.len(), 0);
    }

    #[test]
    fn collects_record_and_trait_field_sets_composes_and_record_generics() {
        // A generic record composing a field-only trait, plus that trait — the
        // TY4c prerequisite's whole collection surface in one fixture.
        let src = "mod M\n\ntrait Timestamped { at: Instant }\n\n\
                   record Event<T> composes Timestamped { name: String, payload: T }\n";
        let (collected, mut interner) = collect(src);
        assert!(
            collected.diagnostics.is_empty(),
            "clean module: {:?}",
            collected.diagnostics
        );
        // Intern every name up front so the immutable side-table queries below
        // never overlap a mutable `intern` borrow.
        let (ts_sym, event_sym, name_sym, payload_sym, at_sym) = (
            interner.intern("Timestamped"),
            interner.intern("Event"),
            interner.intern("name"),
            interner.intern("payload"),
            interner.intern("at"),
        );
        let ItemRef::Trait(ts) = collected.scope.lookup(ts_sym).expect("trait").item else {
            panic!("Timestamped should collect as a trait");
        };
        let ItemRef::Type(event) = collected.scope.lookup(event_sym).expect("record").item else {
            panic!("Event should collect as a type");
        };

        // Record body fields: `name`, `payload` — in source order, interned.
        let rfields = interner.record_fields(event).to_vec();
        assert_eq!(rfields.len(), 2);
        assert_eq!(interner.field_data(rfields[0]).name, name_sym);
        assert_eq!(interner.field_data(rfields[1]).name, payload_sym);

        // Trait body field: `at`.
        let tfields = interner.trait_fields(ts).to_vec();
        assert_eq!(tfields.len(), 1);
        assert_eq!(interner.field_data(tfields[0]).name, at_sym);

        // Composed traits recorded by head name (resolution to TraitId is TY4c).
        assert_eq!(interner.composed_traits(event), [ts_sym]);

        // The record's generic param `T` is registered (the arm previously
        // skipped this), uniformly with `data` / `newtype`.
        assert_eq!(interner.generic_params(event).len(), 1);
    }

    #[test]
    fn collects_newtype_rep_components_and_composed_traits() {
        // The V3c declaration surface (root `Types.ck`): a named-tuple rep
        // and a trailing `composes` clause on a `newtype`. The rep registers
        // as a NAMED shape — one FieldId per labeled component, in source
        // order — never as a positional `Tuple`; the composes head names go
        // into the same TypeId-keyed table a `record` / `data` uses.
        let src = "mod M\n\ntrait Sized2 { }\n\n\
                   newtype Str<size: u16> = (| position: u64, len: u64 |) composes Sized2\n";
        let (collected, mut interner) = collect(src);
        assert!(
            collected.diagnostics.is_empty(),
            "clean module: {:?}",
            collected.diagnostics
        );
        let (str_sym, sized_sym, position_sym, len_sym) = (
            interner.intern("Str"),
            interner.intern("Sized2"),
            interner.intern("position"),
            interner.intern("len"),
        );
        let ItemRef::Type(str_id) = collected.scope.lookup(str_sym).expect("newtype").item else {
            panic!("Str should collect as a type");
        };
        let rep = interner.newtype_rep(str_id).to_vec();
        assert_eq!(rep.len(), 2);
        assert_eq!(interner.field_data(rep[0]).name, position_sym);
        assert_eq!(interner.field_data(rep[1]).name, len_sym);
        assert_eq!(interner.composed_traits(str_id), [sized_sym]);
    }

    #[test]
    fn positional_tuple_target_registers_no_rep() {
        // `newtype P = (| u8, u8 |)` — a positional tuple is an alias target,
        // not the §2a named tuple; no rep components register.
        let (collected, mut interner) = collect("mod M\n\nnewtype P = (| u8, u8 |)\n");
        assert!(collected.diagnostics.is_empty());
        let p_sym = interner.intern("P");
        let ItemRef::Type(p_id) = collected.scope.lookup(p_sym).expect("newtype").item else {
            panic!("P should collect as a type");
        };
        assert!(interner.newtype_rep(p_id).is_empty());
    }
}
