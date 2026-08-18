//! Field typing + field rules — `TY4c`'s record/trait field surface.
//!
//! Three front-loaded pieces, all siblings of [`crate::lift_signatures`] and
//! [`crate::build_coherence_table`] (project-global, loader-agnostic, run before
//! the per-body walk):
//!
//! - [`FieldTypeTable`] / [`build_field_types`] — lift every `record` / `trait`
//!   body field's *type* (deferred by N1, which recorded only name + span) into
//!   a [`FieldId`]-keyed table. The body walker reads it to type a
//!   `record.field` access (`docs/impl/type-system/traits-and-dispatch.md#trait-fields-are-monomorphized`).
//! - [`check_field_rules`] — the two field-level diagnostics:
//!   - **E0711** — a `composes Equals` / `composes Hash` whose field types do
//!     not themselves satisfy the derived trait (per the coherence table after
//!     the auto-derive pass).
//!   - **E0727** — a `record` field whose name collides with a field a composed
//!     trait contributes ([decided 2026-05-28](../../../../docs/impl/type-system/TY4-constraints-and-coherence.md#whats-open)).
//!
//! Generic-**record** field types still lift against an **empty** generic map: a
//! field of a record's own type parameter (`record Box<T> { val: T }`) lifts to
//! [`Ty::Unknown`] (fail-soft) rather than a `Ty::Var`, because records do not
//! yet allocate `TypeVarId`s (only `fn` signatures do, slice TY3). A **newtype**
//! rep, however, DOES thread the declaration's own generics (debt #16): a rep
//! component naming a type parameter (`newtype Box<T> = (| val: T |)`) lifts to
//! that parameter's [`Ty::Var`] via [`newtype_generic_binders`], not `Unknown`.
//! The var numbering is positional and local to the rep lift — a newtype rep is
//! not yet consumed through an instantiating access path, so no downstream
//! substitution depends on it; the same `Ty::Var` extension for records lands
//! when record generics get canonical vars.

use std::collections::HashMap;

use ck_diag::Diagnostic;
use ck_hir::{FieldId, Interner, ItemRef, ModuleScope, TraitId, TypeId};
use ck_resolve::ProjectModuleTable;
use ck_syntax::{DataDecl, DeclHead, NameToken, RecordDecl, RecordField, child_nodes};

use crate::Ty;
use crate::coherence::{ProjectCoherenceTable, Satisfies, is_derivable, lookup_trait};
use crate::diag::{e0711, e0727, e0753};
use crate::field_access::trait_contributed_field;
use crate::lift::lift_type_ref;
use crate::signature::ParsedModule;

/// The project-global field-type cache: one [`Ty`] per record / trait body
/// [`FieldId`]. Read-only after [`build_field_types`] returns; the body walker
/// only looks up.
#[derive(Default, Debug)]
pub struct FieldTypeTable {
    types: HashMap<FieldId, Ty>,
}

impl FieldTypeTable {
    /// A fresh, empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The lifted type of `field`, if it was collected. Absence means the field
    /// belongs to an uncollected owner or its type lifted from an unsupported
    /// shape — the caller treats it as [`Ty::Unknown`] (fail-soft).
    #[must_use]
    pub fn type_of(&self, field: FieldId) -> Option<&Ty> {
        self.types.get(&field)
    }

    /// Every field type this table holds — the **declared type applications**
    /// of every `record` body field, `trait` field and `newtype` rep component
    /// in the project, already carrying their arity defaults (a bare `String`
    /// arrived here as `String<64>`; see `crate::lift::value_slot`).
    ///
    /// The order is the underlying `HashMap`'s and therefore not stable across
    /// processes. That is safe for exactly one kind of consumer: one whose
    /// result does not depend on the order it sees them in — the size memo
    /// ([`crate::ProjectSizeTable`]) keys on the `Ty` itself and stores rows in
    /// `Ty` order. Anything that reads the FIRST of these, or writes them into
    /// a sequence, must sort first — `ProjectCoherenceTable::traits_for`
    /// carries the measurement of what an unsorted sweep cost.
    pub fn declared_types(&self) -> impl Iterator<Item = &Ty> {
        self.types.values()
    }

    /// Number of cached field types.
    #[must_use]
    pub fn len(&self) -> usize {
        self.types.len()
    }

    /// Whether the cache holds no field types.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }

    /// Insert one field type directly. Test-only: the `arena_size` adapter tests
    /// populate a table without a full CST/resolve pass (the real builder is
    /// [`build_field_types`]).
    #[cfg(test)]
    pub(crate) fn insert_for_test(&mut self, field: FieldId, ty: Ty) {
        self.types.insert(field, ty);
    }
}

/// Lift every `record` / `trait` body field's type — and every `newtype`
/// named-tuple rep component's type — into a [`FieldTypeTable`].
/// Mirrors [`crate::lift_signatures`]: one pass over all pages, each field's
/// type resolved against its own module scope. The field-id list N1 recorded
/// (`record_fields` / `trait_fields` / `newtype_reps`) is zipped, in source
/// order, with the declaration's CST fields — the same named-field order N1
/// collected.
#[must_use]
pub fn build_field_types<'a>(
    pages: impl IntoIterator<Item = ParsedModule<'a>>,
    project: &ProjectModuleTable,
    interner: &mut Interner,
) -> FieldTypeTable {
    let mut table = FieldTypeTable::new();
    for page in pages {
        let Some(scope) = project.scope(page.module) else {
            continue;
        };
        for node in child_nodes(page.tree) {
            match DeclHead::from_node(node) {
                Some(DeclHead::Record(record)) => {
                    let ids = owner_field_ids(record.name(), page.src, scope, interner, false);
                    collect_field_types(
                        &ids,
                        record.fields(),
                        page.src,
                        scope,
                        interner,
                        &mut table,
                    );
                }
                Some(DeclHead::Trait(trait_decl)) => {
                    let ids = owner_field_ids(trait_decl.name(), page.src, scope, interner, true);
                    collect_field_types(
                        &ids,
                        trait_decl.fields(),
                        page.src,
                        scope,
                        interner,
                        &mut table,
                    );
                }
                // A `newtype`'s named-tuple rep components lift exactly like
                // record fields: zip the [`FieldId`]s N1 registered with the
                // rep's labeled component type references, in source order,
                // and lift each through the one normal type-lift path — under
                // the newtype's OWN generic binders (debt #16), so a rep
                // component naming a declaration type parameter (`newtype
                // Box<T> = (| val: T |)`) lifts to its [`Ty::Var`] rather than
                // the empty-generic-map fail-soft `Unknown`.
                Some(DeclHead::Newtype(newtype)) => {
                    let ids = newtype_rep_ids(newtype.name(), page.src, scope, interner);
                    let Some(rep) = newtype.rep() else { continue };
                    let generics = newtype_generic_binders(newtype, page.src, interner);
                    for (id, (_, tref)) in ids.iter().zip(rep.tuple_labeled_components()) {
                        let ty = lift_type_ref(Some(tref), page.src, scope, interner, &generics);
                        table.types.insert(*id, ty);
                    }
                }
                _ => {}
            }
        }
    }
    table
}

/// The body field-ids of a record / trait whose name token is `name`, resolved
/// through module scope. `is_trait` selects which side-table to read; a missing
/// name or a name that resolves to the wrong kind yields an empty list.
fn owner_field_ids(
    name: Option<NameToken>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    is_trait: bool,
) -> Vec<FieldId> {
    let Some(name) = name else { return Vec::new() };
    let sym = interner.intern(name.text(src));
    let Some(entry) = scope.lookup(sym) else {
        return Vec::new();
    };
    match (is_trait, entry.item) {
        (false, ItemRef::Type(id)) => interner.record_fields(id).to_vec(),
        (true, ItemRef::Trait(id)) => interner.trait_fields(id).to_vec(),
        _ => Vec::new(),
    }
}

/// The named-tuple rep component ids of a `newtype` whose name token is
/// `name`, resolved through module scope — the sibling of [`owner_field_ids`]
/// reading the `newtype_reps` side-table instead of a body-field one. A
/// missing name, a name that resolves to a non-type, or a rep-less newtype
/// yields an empty list.
fn newtype_rep_ids(
    name: Option<NameToken>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Vec<FieldId> {
    let Some(name) = name else { return Vec::new() };
    let sym = interner.intern(name.text(src));
    let Some(entry) = scope.lookup(sym) else {
        return Vec::new();
    };
    match entry.item {
        ItemRef::Type(id) => interner.newtype_rep(id).to_vec(),
        _ => Vec::new(),
    }
}

/// The newtype's **type** generic parameters as a [`GenericParam`] map, in
/// declaration order (`[T]` for `newtype Box<T>`), skipping value parameters
/// (`size: Size` — a value parameter carries a type annotation). Each type
/// parameter draws a positional [`TypeVarId`] so a rep component naming it
/// (`(| val: T |)`) lifts to that `Ty::Var` (debt #16) instead of the empty-map
/// `Unknown`. The var ids are local to this one rep lift — a newtype's rep
/// components are not yet consumed through an instantiating access path, so the
/// numbering need only be internally consistent (the same discipline
/// [`crate::trait_methods`]'s `trait_type_params` follows).
fn newtype_generic_binders(
    newtype: ck_syntax::NewtypeDecl<'_>,
    src: &str,
    interner: &mut Interner,
) -> Vec<crate::lift::GenericParam> {
    let mut binders = Vec::new();
    let mut next = 0u32;
    for param in newtype.generic_params() {
        // A value parameter (`size: Size`) carries an annotation and is NOT a
        // type binder; only bare type parameters (`T`) bind here.
        if param.annotation().is_some() {
            continue;
        }
        let tok = param.name();
        binders.push(crate::lift::GenericParam::ty(
            interner.intern(tok.text(src)),
            crate::TypeVarId(next),
            tok.span,
        ));
        next += 1;
    }
    binders
}

/// Zip a collected field-id list with the declaration's CST fields (in the same
/// named-field source order N1 walked) and lift each field's type into `table`.
fn collect_field_types<'a>(
    field_ids: &[FieldId],
    cst_fields: impl Iterator<Item = RecordField<'a>>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    table: &mut FieldTypeTable,
) {
    let named: Vec<RecordField<'a>> = cst_fields.filter(|f| f.name().is_some()).collect();
    for (id, field) in field_ids.iter().zip(named) {
        let ty = lift_type_ref(field.ty(), src, scope, interner, &[]);
        table.types.insert(*id, ty);
    }
}

/// The two `TY4c` field-level checks over every `record`: **E0711** (a derived
/// `Equals` / `Hash` whose field types are not themselves derivable) and
/// **E0727** (a record field colliding with a composed trait's contributed
/// field). Run after [`build_coherence_table`](crate::build_coherence_table)
/// (so the derived rows are present) and [`build_field_types`].
#[must_use]
pub fn check_field_rules<'a>(
    pages: impl IntoIterator<Item = ParsedModule<'a>>,
    project: &ProjectModuleTable,
    coherence: &ProjectCoherenceTable,
    field_types: &FieldTypeTable,
    interner: &mut Interner,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for page in pages {
        let Some(scope) = project.scope(page.module) else {
            continue;
        };
        for node in child_nodes(page.tree) {
            match DeclHead::from_node(node) {
                Some(DeclHead::Record(record)) => {
                    check_composes_are_traits(
                        record.composed_traits(),
                        page.src,
                        interner,
                        &mut diagnostics,
                    );
                    check_one_record(
                        record,
                        page.src,
                        scope,
                        coherence,
                        field_types,
                        interner,
                        &mut diagnostics,
                    );
                }
                Some(DeclHead::Data(data)) => {
                    check_composes_are_traits(
                        data.composed_traits(),
                        page.src,
                        interner,
                        &mut diagnostics,
                    );
                    check_one_data(data, page.src, scope, coherence, interner, &mut diagnostics);
                }
                // A `newtype` composes traits too (`newtype String composes
                // Equals, Ord, …`); it contributes no derive/collision check
                // (no record body), but its `composes` names must still name
                // real traits — the E0753 gate (debt #14).
                Some(DeclHead::Newtype(newtype)) => {
                    check_composes_are_traits(
                        newtype.composed_traits(),
                        page.src,
                        interner,
                        &mut diagnostics,
                    );
                }
                _ => {}
            }
        }
    }
    diagnostics
}

/// **E0753** — every `composes` name must resolve to a real `trait`. A composed
/// identifier that names **no** trait anywhere in the closure (`newtype X = u8
/// composes NoSuchTrait`) is diagnosed at the `composes` site (debt #14). The
/// probe is the project-global trait roster
/// ([`Interner::trait_name_declared`]), not the per-module `scope.lookup`: a
/// type may lawfully compose a trait declared in another unit (`Types.ck`'s
/// `String composes Equals`, `Equals` living in `Prelude.ck`), and that
/// cross-module-real trait must stay clean — only a name declared as a trait
/// **nowhere** fires. One diagnostic per offending composed token.
fn check_composes_are_traits(
    composed: impl Iterator<Item = NameToken>,
    src: &str,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for trait_tok in composed {
        let text = trait_tok.text(src);
        let sym = interner.intern(text);
        if !interner.trait_name_declared(sym) {
            diagnostics.push(e0753(text, trait_tok.span));
        }
    }
}

/// **E0711** for a `data` declaration: a `data … composes Equals` / `composes
/// Hash` auto-derives field-by-field over **each variant payload** (tag-then-
/// payload, `docs/impl/type-system/TY4-constraints-and-coherence.md#auto-derive-is-body-generation-not-a-new-typing-path`).
/// Every payload slot — named (`Wrapped { val: T }`) or positional (`Some(T)`) —
/// must itself satisfy the derived trait. A slot the coherence table decides is
/// `No` fires E0711, labelled by the field name (named) or the rendered type
/// (positional). The collision check (E0727) is record-only — a `data` variant
/// contributes no trait fields of its own.
fn check_one_data(
    data: DataDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    coherence: &ProjectCoherenceTable,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for trait_tok in data.composed_traits() {
        if !is_derivable(trait_tok.text(src)) {
            continue;
        }
        let Some(trait_id) = lookup_trait(trait_tok, src, scope, interner) else {
            continue;
        };
        let trait_name = interner
            .resolve(interner.trait_data(trait_id).name)
            .to_owned();
        // Each payload slot — named (`Wrapped { val: T }`, labelled by field
        // name) or positional (`Some(T)`, labelled by rendered type) — must
        // itself satisfy the derived trait, else E0711 at the slot.
        for variant in data.variants() {
            for field in variant.named_payload_fields() {
                let Some(name_tok) = field.name() else {
                    continue;
                };
                let ty = lift_type_ref(field.ty(), src, scope, interner, &[]);
                let label = name_tok.text(src).to_owned();
                emit_if_underivable(
                    &ty,
                    &label,
                    name_tok.span,
                    trait_id,
                    &trait_name,
                    trait_tok,
                    coherence,
                    interner,
                    diagnostics,
                );
            }
            for tref in variant.positional_payload_types() {
                let span = tref.node().span;
                let ty = lift_type_ref(Some(tref), src, scope, interner, &[]);
                let label = crate::check_util::render_ty(&ty, interner);
                emit_if_underivable(
                    &ty,
                    &label,
                    span,
                    trait_id,
                    &trait_name,
                    trait_tok,
                    coherence,
                    interner,
                    diagnostics,
                );
            }
        }
    }
}

/// Fire **E0711** if `ty` does not satisfy the derived `trait_id` (the coherence
/// table decides `No`); a `Yes` / `Unknown` (primitive or fail-soft) slot
/// passes. Shared by the record-field and data-payload derive checks so both
/// phrase the same diagnostic — `slot_label` is a record/variant field name or
/// a rendered positional-payload type.
#[allow(clippy::too_many_arguments)]
// Reason: the shared E0711 phrasing seam threads the slot identity (type,
// label, span), the trait identity triple, the coherence table, the interner,
// and the diagnostic sink; bundling them would only move the unpacking inward.
fn emit_if_underivable(
    ty: &Ty,
    slot_label: &str,
    slot_span: ck_span::Span,
    trait_id: TraitId,
    trait_name: &str,
    trait_tok: NameToken,
    coherence: &ProjectCoherenceTable,
    interner: &Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if matches!(coherence.decide(trait_id, ty, interner), Satisfies::No) {
        let ty_name = crate::check_util::render_ty(ty, interner);
        diagnostics.push(e0711(
            slot_label,
            &ty_name,
            trait_name,
            slot_span,
            trait_tok.span,
        ));
    }
}

/// Run E0727 then E0711 for one `record`. Both walk the `composes` clause; the
/// collision check (E0727) runs first because a colliding field makes the
/// derive feasibility moot (the user must rename or drop `composes` either way).
fn check_one_record(
    record: RecordDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    coherence: &ProjectCoherenceTable,
    field_types: &FieldTypeTable,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(name) = record.name() else { return };
    let sym = interner.intern(name.text(src));
    let Some(entry) = scope.lookup(sym) else {
        return;
    };
    let ItemRef::Type(type_id) = entry.item else {
        return;
    };
    for trait_tok in record.composed_traits() {
        let Some(trait_id) = lookup_trait(trait_tok, src, scope, interner) else {
            continue;
        };
        check_collision(type_id, trait_id, trait_tok, scope, interner, diagnostics);
        if is_derivable(trait_tok.text(src)) {
            check_derive_fields(
                type_id,
                trait_id,
                trait_tok,
                coherence,
                field_types,
                interner,
                diagnostics,
            );
        }
    }
}

/// **E0727** — every record field whose name also names a field the composed
/// trait `trait_id` contributes, **including transitively** (a field a trait
/// `trait_id` itself `composes` brings in). One diagnostic per colliding field,
/// primary on the `composes` token, secondary on the record's own field
/// declaration. Shares the [`trait_contributed_field`] walk with the read
/// surface so "what a `composes Tr` contributes" is decided in one place.
fn check_collision(
    type_id: TypeId,
    trait_id: TraitId,
    trait_tok: NameToken,
    scope: &ModuleScope,
    interner: &Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let trait_name = interner
        .resolve(interner.trait_data(trait_id).name)
        .to_owned();
    for field_id in interner.record_fields(type_id) {
        let field = interner.field_data(*field_id);
        let mut visited = Vec::new();
        if trait_contributed_field(trait_id, field.name, scope, interner, &mut visited).is_some() {
            let field_name = interner.resolve(field.name).to_owned();
            diagnostics.push(e0727(&field_name, &trait_name, trait_tok.span, field.span));
        }
    }
}

/// **E0711** — every record field whose type does not satisfy the derived trait
/// (`Equals` / `Hash`). A field type the coherence table decides is `No` fires;
/// `Yes` / `Unknown` (a primitive, or a fail-soft lift) pass.
fn check_derive_fields(
    type_id: TypeId,
    trait_id: TraitId,
    trait_tok: NameToken,
    coherence: &ProjectCoherenceTable,
    field_types: &FieldTypeTable,
    interner: &Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let trait_name = interner
        .resolve(interner.trait_data(trait_id).name)
        .to_owned();
    for field_id in interner.record_fields(type_id) {
        let field = interner.field_data(*field_id);
        let Some(field_ty) = field_types.type_of(*field_id).cloned() else {
            continue;
        };
        let label = interner.resolve(field.name).to_owned();
        emit_if_underivable(
            &field_ty,
            &label,
            field.span,
            trait_id,
            &trait_name,
            trait_tok,
            coherence,
            interner,
            diagnostics,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_span::FileId;

    /// The values-V3c resolution law: a `newtype`'s named-tuple rep components
    /// lift through the SAME normal type-lift path record fields take, and the
    /// stored rep is a **named** shape — per-component [`FieldId`]s carrying
    /// the component names — never a positional [`Ty::Tuple`] (§2a: the named
    /// tuple is not `Tuple<…>`). A bogus component type takes the same
    /// fail-soft [`Ty::Unknown`] every other type position takes today.
    #[test]
    fn newtype_rep_components_lift_named_not_as_tuple() {
        let src = "mod M
trait Sized2 { }
newtype Str<size: u16> = (| position: u64, len: u16 |) composes Sized2
newtype Bad = (| oops: Bogus |)
";
        let out = ck_parser::parse(FileId(0), ck_lex::lex(FileId(0), src));
        assert!(out.diagnostics.is_empty(), "parse: {:?}", out.diagnostics);
        let mut interner = Interner::new();
        crate::scalar::tests::register_test_leaves(&mut interner);
        let linked = ck_resolve::link_project(
            [ck_resolve::ModuleFile {
                tree: &out.tree,
                src,
                role: ck_resolve::FileRole::Impl,
            }],
            &mut interner,
        );
        let table = build_field_types(
            [crate::ParsedModule {
                tree: &out.tree,
                src,
                module: linked.file_modules[0],
            }],
            &linked.modules,
            &mut interner,
        );

        let scope = linked.modules.scope(linked.file_modules[0]).unwrap();
        let str_sym = interner.intern("Str");
        let ItemRef::Type(str_id) = scope.lookup(str_sym).unwrap().item else {
            panic!("Str resolves to a type");
        };

        // The stored rep is the NAMED shape: FieldIds carrying the component
        // names, in source order — not a `Ty::Tuple` and not a `Tuple` nominal.
        let rep = interner.newtype_rep(str_id).to_vec();
        let names: Vec<&str> = rep
            .iter()
            .map(|f| interner.resolve(interner.field_data(*f).name))
            .collect();
        assert_eq!(names, ["position", "len"]);

        // Each component's type lifted through the normal path to the
        // declared scalar leaf's nominal.
        let u64_sym = interner.intern("u64");
        let u16_sym = interner.intern("u16");
        let u64_leaf = interner.well_known_scalar(u64_sym).unwrap();
        let u16_leaf = interner.well_known_scalar(u16_sym).unwrap();
        assert_eq!(
            table.type_of(rep[0]),
            Some(&Ty::nominal(u64_leaf, Vec::new()))
        );
        assert_eq!(
            table.type_of(rep[1]),
            Some(&Ty::nominal(u16_leaf, Vec::new()))
        );
        assert!(
            rep.iter()
                .all(|f| !matches!(table.type_of(*f), Some(Ty::Tuple(_)))),
            "a rep component is a component type, never a positional Tuple"
        );

        // A bogus component type takes the SAME fail-soft `Unknown` every
        // record field / fn param takes today (measured V3c baseline — the
        // unresolved-type-position diagnostic is a later slice, uniformly).
        let bad_sym = interner.intern("Bad");
        let ItemRef::Type(bad_id) = scope.lookup(bad_sym).unwrap().item else {
            panic!("Bad resolves to a type");
        };
        let bad_rep = interner.newtype_rep(bad_id).to_vec();
        assert_eq!(bad_rep.len(), 1);
        assert_eq!(table.type_of(bad_rep[0]), Some(&Ty::Unknown));
    }

    /// Debt #16: a `newtype`'s rep component naming the declaration's OWN
    /// generic parameter (`newtype Box<T> = (| val: T |)`) lifts to that
    /// parameter's [`Ty::Var`] — threaded through the newtype's generic binders
    /// — never the empty-generic-map fail-soft [`Ty::Unknown`]. A value
    /// parameter (`size: Size`) is skipped, so `T` is the first (and only) type
    /// binder, `Ty::Var(0)`.
    #[test]
    fn newtype_rep_component_naming_own_generic_lifts_to_var() {
        let src = "mod M
newtype Box<T> = (| val: T |)
newtype Pair<T, size: Size> = (| first: T |)
";
        let out = ck_parser::parse(FileId(0), ck_lex::lex(FileId(0), src));
        assert!(out.diagnostics.is_empty(), "parse: {:?}", out.diagnostics);
        let mut interner = Interner::new();
        crate::scalar::tests::register_test_leaves(&mut interner);
        let linked = ck_resolve::link_project(
            [ck_resolve::ModuleFile {
                tree: &out.tree,
                src,
                role: ck_resolve::FileRole::Impl,
            }],
            &mut interner,
        );
        let table = build_field_types(
            [crate::ParsedModule {
                tree: &out.tree,
                src,
                module: linked.file_modules[0],
            }],
            &linked.modules,
            &mut interner,
        );
        let scope = linked.modules.scope(linked.file_modules[0]).unwrap();

        // `Box<T>`'s `val` lifts to the type binder `T` → `Ty::Var(0)`, not
        // `Unknown` (the debt-#16 fix).
        let box_sym = interner.intern("Box");
        let ItemRef::Type(box_id) = scope.lookup(box_sym).unwrap().item else {
            panic!("Box resolves to a type");
        };
        let box_rep = interner.newtype_rep(box_id).to_vec();
        assert_eq!(box_rep.len(), 1);
        assert_eq!(
            table.type_of(box_rep[0]),
            Some(&Ty::Var(crate::TypeVarId(0)))
        );

        // `Pair<T, size: Size>`'s `first` also resolves `T` to the FIRST type
        // binder (`Ty::Var(0)`) — the value parameter `size` is not a binder,
        // so it does not consume the `0` slot.
        let pair_sym = interner.intern("Pair");
        let ItemRef::Type(pair_id) = scope.lookup(pair_sym).unwrap().item else {
            panic!("Pair resolves to a type");
        };
        let pair_rep = interner.newtype_rep(pair_id).to_vec();
        assert_eq!(pair_rep.len(), 1);
        assert_eq!(
            table.type_of(pair_rep[0]),
            Some(&Ty::Var(crate::TypeVarId(0)))
        );
    }
}
