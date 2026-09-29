//! `record.field` access typing — the read-only half of `TY4c`'s field surface.
//!
//! The body walker ([`crate::check`]) synthesizes a `FieldAccess`'s receiver,
//! then hands the receiver type here to resolve the accessed field. Pure lookup
//! over the project-global side-tables (no mutation, no diagnostics), split out
//! of the walker so [`crate::check`] stays under the R3 file-line cap.
//!
//! Resolution mirrors the TY4 design:
//! - a concrete [`Ty::Nominal`] — the record's own field, else a field a trait
//!   it `composes` contributes;
//! - a [`Ty::Var`] under a `where T is Trait` bound — a field the bound trait
//!   contributes (`e.hint` typed by `where E is Error`). The bound IS the
//!   manifest information that makes the trait's field set visible.
//!
//! A field resolving to none of these is reported as **E0718** (unknown field)
//! by [`synth_field_access`], the body-walker entry — pairing a pure lookup
//! ([`read_field`]) with a `&mut Walker` entry, the same split
//! [`crate::method_call`] uses.

use ck_hir::{ExprId, FieldId, Interner, ItemRef, ModuleScope, Symbol, TraitId, TypeId};
use ck_span::Span;

/// The one reserved rep accessor of the newtype convention (`Types.ck`, TWO
/// CONVENTIONS): on any `newtype`, the synthetic field named `value` reads the
/// newtype's REPRESENTATION — `v.value : R` — and "there is no other". This is a
/// single language-level reserved spelling applied generically to *every*
/// newtype, not a per-type name probe (`resolve == "String"`, forbidden by
/// CLAUDE.md); it is the surface twin of `N(r)` construction.
const REP_ACCESSOR: &str = "value";

use crate::check::Walker;
use crate::check_util::ERROR_NAME;
use crate::diag::e0718;
use crate::fields::FieldTypeTable;
use crate::predicate::{Predicate, PredicateBound};
use crate::{ExistentialKind, Ty, TypeVarId};

/// Type a `receiver.field` read (`TY4c` read side; `TY6` owns the not-found
/// diagnostic) and update the walker's side-table. Synthesizes the receiver,
/// resolves the field via [`read_field`], and routes the [`FieldOutcome`]: a
/// hit types the access; a [`Missing`](FieldOutcome::Missing) fires **E0718**
/// (the receiver is a record / bound variable with no such field) and types
/// `Unknown`; an [`Opaque`](FieldOutcome::Opaque) receiver fail-softs silently.
/// A free function over `&mut Walker` so the body-walker file stays under the
/// R3 cap, mirroring [`crate::method_call::synth_method_call`].
pub(crate) fn synth_field_access(
    cx: &mut Walker<'_>,
    access: ExprId,
    receiver: ExprId,
    field_name: Symbol,
) -> Ty {
    let span = cx.body.expr(access).span;
    // A type name in value position denotes its ATTRIBUTE RECORD
    // (`plan_sizes.md` §1.3): `u64.size` reads a member off `u64`'s
    // `{ bits, signed, float }` block, so `.` keeps its exact `docs/syntax.md`
    // meaning. Keyed on the receiver's resolution SHAPE — a bare reference the
    // resolver bound to a type — never on a type's name, and never before the
    // resolver's own local → module → nominal order has run (§1.3 consequence
    // 1: a local `u64` shadows the type, the same way it shadows the ambient
    // `sizeof`). A record's field set stays the record's; only a receiver that
    // IS a type reaches here.
    if let ck_hir::ExprKind::Ref(ck_hir::Resolution::Item(ItemRef::Type(id))) =
        cx.body.expr(receiver).kind
    {
        return type_attr_access(cx, id, field_name, span);
    }
    let recv_ty = cx.synth(receiver);
    let outcome = match &recv_ty {
        // The closed `Error` existential exposes exactly the fields the `Error`
        // trait contributes (`e.hint`, …) — resolved against the trait of that
        // name via the same TY4 trait-field walk a `where E is Error` bound uses.
        Ty::Existential(ExistentialKind::Error) => {
            existential_error_field(field_name, cx.interner, cx.scope, cx.field_types)
        }
        _ => read_field(
            &recv_ty,
            field_name,
            cx.scope,
            cx.field_types,
            cx.caller_predicates,
            cx.interner,
        ),
    };
    match outcome {
        FieldOutcome::Found(ty) => ty,
        // A value parameter the receiver's type fills (`xs.size` on a
        // `List<Int, 8>`): the number is in the type, so the read folds.
        FieldOutcome::Bound(ty, value) => {
            cx.results
                .bound_reads
                .insert(access, crate::BoundRead::Folded(value));
            ty
        }
        // A bound the signature reads off a parameter (`xs: List<Int,
        // count>`): the caller's number, settled per stamp.
        FieldOutcome::SigBound(ty, bound) => {
            cx.results
                .bound_reads
                .insert(access, crate::BoundRead::Sig(bound));
            ty
        }
        // An impl's value binder (`c: List<T, n>`): settled per stamp.
        FieldOutcome::BinderBound(ty, binder) => {
            cx.results
                .bound_reads
                .insert(access, crate::BoundRead::Binder(binder));
            ty
        }
        FieldOutcome::Missing => {
            // Ruling 3: the value parameter a bound-free PARAMETER's type
            // leaves off is its caller's number, read per stamp.
            if let Some(ty) =
                crate::bound_free::param_bound_read(cx, access, receiver, &recv_ty, field_name)
            {
                return ty;
            }
            let name = cx.interner.resolve(field_name).to_owned();
            cx.diagnostics
                .push(e0718(&name, &recv_ty, span, cx.interner));
            Ty::Unknown
        }
        FieldOutcome::Opaque => Ty::Unknown,
    }
}

/// Type a `T.attr` read off a type's attribute record (`plan_sizes.md` §1.3).
/// The field set is a function of `T`'s DECLARATION — `.size` is derived for
/// every type (decision G), the declared machine attributes only where a
/// machine-attribute block was declared — so a miss (`Person.bits`,
/// `Person.nonsense`) is the ordinary unknown-field **E0718**, with no
/// leaf-only special case anywhere. The access's VALUE is folded later, off
/// the same one law ([`ck_types::fold_type_attr`]).
fn type_attr_access(cx: &mut Walker<'_>, id: TypeId, field_name: Symbol, span: Span) -> Ty {
    if let Some((_, ty)) = crate::read_type_attr(id, field_name, cx.interner) {
        return ty;
    }
    let name = cx.interner.resolve(field_name).to_owned();
    let recv_ty = Ty::nominal(id, Vec::new());
    cx.diagnostics
        .push(e0718(&name, &recv_ty, span, cx.interner));
    Ty::Unknown
}

/// The result of resolving a `receiver.field` read against the receiver's type.
/// The walker routes it: [`Found`](FieldOutcome::Found) types the access;
/// [`Missing`](FieldOutcome::Missing) fires **E0718** (the receiver is a record
/// — or a bound type variable — but declares no such field);
/// [`Opaque`](FieldOutcome::Opaque) fail-softs to [`Ty::Unknown`] with no
/// diagnostic (the receiver shape carries no field surface to probe — an
/// [`Ty::Unknown`], an unbound variable, a primitive, …).
pub(crate) enum FieldOutcome {
    Found(Ty),
    /// A value parameter filled with an integer (`size` on `List<Int, 8>`):
    /// its declared type and the number (`docs/05-control.md` ruling 3).
    Bound(Ty, u64),
    /// A value parameter filled with a bound its signature reads off a
    /// parameter (`size` on `List<Int, count>`): its declared type and the
    /// bound a stamp settles.
    SigBound(Ty, crate::ParamBound),
    /// A value parameter filled with an impl's value binder (`size` on
    /// `List<T, n>`): its declared type and the binder a stamp settles.
    BinderBound(Ty, Symbol),
    Missing,
    Opaque,
}

/// Resolve a `receiver.field` read from the already-synthesized receiver type
/// (`TY4c` / `TY6`). Mirrors the two manifest-typed cases: a concrete record
/// (own field, then a composed trait's contributed field) and a `where T is
/// Trait`-bound type variable (the bound trait's field). Pure lookup — the
/// walker emits the diagnostic from the returned [`FieldOutcome`].
pub(crate) fn read_field(
    recv_ty: &Ty,
    field_name: Symbol,
    scope: &ModuleScope,
    field_types: &FieldTypeTable,
    caller_predicates: &[Predicate],
    interner: &Interner,
) -> FieldOutcome {
    match recv_ty {
        // The reserved rep accessor `v.value` (`Types.ck` convention) is checked
        // FIRST on a nominal: on a `newtype` the name `value` reads the rep — the
        // reservation is absolute, so a (pathological) user field literally named
        // `value` on a *newtype* is shadowed by the rep. Records carry no rep, so
        // `newtype_rep_value` returns `None` for them and their own `value` field
        // resolves normally below — records are untouched by the reservation.
        Ty::Nominal { id, args } => match newtype_rep_value(*id, field_name, field_types, interner)
        {
            Some(ty) => FieldOutcome::Found(ty),
            None => match record_field_id(*id, field_name, scope, interner) {
                Some(fid) => FieldOutcome::Found(field_type_of_id(fid, field_types)),
                // A record field miss is not the end: a **value parameter** of the
                // nominal (`String<64>`'s `size`, `Car<4>`'s `passengers`) is BOTH a
                // type slot and a readable value field (`plan_parameters.md`). The
                // parameter lives in `args` as a `Ty::Value { name, ty, .. }`; scan
                // for one whose name is the accessed field and yield its declared
                // type. ONE generic law over any parameter — never a `== "size"`
                // name probe. A genuine miss still falls to E0718.
                None => value_param_field(args, field_name),
            },
        },
        Ty::Var(var) => field_in_bound_traits(
            *var,
            field_name,
            scope,
            caller_predicates,
            field_types,
            interner,
        ),
        // A NAMED tuple (`(| position: u8, size: usize |)`) is record-like: its
        // components are addressed by label, so a read resolves the field name
        // against the carried labels — a hit types the component, a miss is
        // E0718 (`plan_values_02.md` §2a).
        Ty::NamedTuple(components) => match components.iter().find(|(n, _)| *n == field_name) {
            Some((_, ty)) => FieldOutcome::Found(ty.clone()),
            None => FieldOutcome::Missing,
        },
        // A positional tuple carries NO field surface — every name access is
        // unknown (E0718 renders the tuple type honestly); it is not an opaque
        // fail-soft (that silently typed `Unknown` for any name — debts #23/P17).
        Ty::Tuple(_) => FieldOutcome::Missing,
        _ => FieldOutcome::Opaque,
    }
}

/// The reserved rep accessor of the newtype convention: `v.value` on a
/// `newtype` reads its REPRESENTATION as one synthetic field typed at the rep
/// (`Types.ck`, TWO CONVENTIONS — `v.value : R`, "there is no other"). The rep
/// itself is [`newtype_rep_ty`]'s one law over both rep shapes; this function
/// adds only the accessor-name reservation on top of it.
///
/// Returns `None` — falling through to the record-field / value-param lookups
/// and, ultimately, E0718 — unless the accessed name is the reserved
/// [`REP_ACCESSOR`] *and* `id` is a newtype carrying a rep (named-tuple OR scalar).
/// A rep-less nominal (a record, a `data`, a bare `newtype List<T, size>`) has no
/// rep to read, so `.value` on it is an ordinary unknown field. No `resolve ==
/// "String"` probe: the reservation is by the single accessor spelling, applied to
/// any newtype.
fn newtype_rep_value(
    id: TypeId,
    field_name: Symbol,
    field_types: &FieldTypeTable,
    interner: &Interner,
) -> Option<Ty> {
    if interner.resolve(field_name) != REP_ACCESSOR {
        return None;
    }
    newtype_rep_ty(id, field_types, interner)
}

/// The representation type of a `newtype` `id` — the ONE rep-type law, in the
/// two rep SHAPES a `newtype` declaration can take:
///
/// - a **named-tuple** rep (`newtype String<size> = (| position: usize, len:
///   usize |)`) is the tuple N1 registered under it (`newtype_reps`), each
///   component typed by the field-type table, so the rep is that
///   [`Ty::NamedTuple`] and `s.value.len` chains through the named-tuple
///   projection (§2a);
/// - a **scalar** rep (`newtype Money<c> = i64`, `newtype Handle = usize` —
///   `newtype_scalar_target`) is the underlying scalar leaf: the value IS the one
///   word, so the read is an identity retype (lowered so in
///   `ck_lower::newtype_lower`).
///
/// `None` for a rep-less nominal (a record, a `data`, a bare `newtype List<T,
/// size>` with no rep at all) — there is nothing to read and nothing to
/// construct from.
///
/// **Both convention surfaces read this one function**, so a value's rep-read
/// type and its construction-argument type are identical by construction: the
/// read accessor `v.value` ([`newtype_rep_value`]) and the constructor `N(r)`
/// ([`crate::newtype_ctor`]). Answering only the named-tuple shape here — which
/// is what this function used to do, leaving the scalar shape to a second arm at
/// the accessor and to nothing at all at the constructor — made a scalar-rep
/// `N(r)` synthesize `Unknown`, which then dropped its coherence key and left
/// every operator over it unlowered.
pub(crate) fn newtype_rep_ty(
    id: TypeId,
    field_types: &FieldTypeTable,
    interner: &Interner,
) -> Option<Ty> {
    let rep = interner.newtype_rep(id);
    if rep.is_empty() {
        return interner
            .newtype_scalar_target(id)
            .map(|leaf| Ty::nominal(leaf, Vec::new()));
    }
    let components: Vec<(Symbol, Ty)> = rep
        .iter()
        .map(|fid| {
            (
                interner.field_data(*fid).name,
                field_type_of_id(*fid, field_types),
            )
        })
        .collect();
    Some(Ty::named_tuple(components))
}

/// Scan a nominal's type `args` for a **value parameter** whose name is
/// `field_name`, yielding its declared type — the parameter-as-value-field read
/// of `plan_parameters.md` (`s.size` on a `String<64>`). One generic scan over
/// the [`Ty::Value`] arguments the lift threads (`String<64>` carries
/// `Ty::Value { name: size, ty: Size, .. }`); it matches ANY parameter by its
/// interned name, never a hardcoded spelling. No match is
/// [`Missing`](FieldOutcome::Missing) (E0718).
fn value_param_field(args: &[Ty], field_name: Symbol) -> FieldOutcome {
    for arg in args {
        if let Ty::Value { name, ty, value } = arg
            && *name == field_name
        {
            return match value {
                crate::ConstValue::Int(v) => FieldOutcome::Bound((**ty).clone(), *v),
                crate::ConstValue::Param(p) => FieldOutcome::SigBound((**ty).clone(), *p),
                crate::ConstValue::Sym(crate::ConstExpr::Param(b)) => {
                    FieldOutcome::BinderBound((**ty).clone(), *b)
                }
                _ => FieldOutcome::Found((**ty).clone()),
            };
        }
    }
    FieldOutcome::Missing
}

/// Resolve a field read on the closed `Error` existential (`catch(e: _) { e.hint }`).
/// The existential's field surface *is* the `Error` trait's contributed fields,
/// so this resolves the trait of name [`ERROR_NAME`] in scope and walks it with
/// the shared [`trait_contributed_field`] machinery. A field the trait
/// contributes is [`Found`](FieldOutcome::Found); a probe with an `Error` trait
/// in scope but no such field is [`Missing`](FieldOutcome::Missing) (E0718); no
/// `Error` trait in scope leaves the existential without a field surface, so
/// [`Opaque`](FieldOutcome::Opaque) (fail-soft — the prelude that declares
/// `Error` is the deferred stdlib unit).
fn existential_error_field(
    field_name: Symbol,
    interner: &mut Interner,
    scope: &ModuleScope,
    field_types: &FieldTypeTable,
) -> FieldOutcome {
    let error_sym = interner.intern(ERROR_NAME);
    let Some(trait_id) = resolve_trait_name(error_sym, scope) else {
        return FieldOutcome::Opaque;
    };
    let mut visited = Vec::new();
    match trait_contributed_field(trait_id, field_name, scope, interner, &mut visited) {
        Some(fid) => FieldOutcome::Found(field_type_of_id(fid, field_types)),
        None => FieldOutcome::Missing,
    }
}

/// Resolve `name` to a [`FieldId`] against a concrete record `type_id`: its own
/// body fields first, then the fields contributed by each trait it `composes`
/// (resolved by head name against module scope). The one shared field-name
/// lookup the construction surface (`TY6` record literal / `with`) and the read
/// surface both call (`docs/impl/type-system/TY6-construction-and-projection.md`
/// — "the field-name resolution is a typed lookup").
pub(crate) fn record_field_id(
    type_id: TypeId,
    name: Symbol,
    scope: &ModuleScope,
    interner: &Interner,
) -> Option<FieldId> {
    if let Some(fid) = field_id_in_set(interner.record_fields(type_id), name, interner) {
        return Some(fid);
    }
    let mut visited = Vec::new();
    for trait_sym in interner.composed_traits(type_id) {
        if let Some(trait_id) = resolve_trait_name(*trait_sym, scope)
            && let Some(fid) =
                trait_contributed_field(trait_id, name, scope, interner, &mut visited)
        {
            return Some(fid);
        }
    }
    None
}

/// Find `name` among the fields trait `trait_id` contributes: its own body
/// fields first, then — transitively — the fields of every trait it itself
/// `composes` (`trait Entity composes Identified` lets a `User composes Entity`
/// read `u.id`). Cycle-guarded by `visited` (an erroneous `composes` cycle
/// terminates instead of looping). The one walk both the read surface and the
/// E0727 collision check share.
pub(crate) fn trait_contributed_field(
    trait_id: TraitId,
    name: Symbol,
    scope: &ModuleScope,
    interner: &Interner,
    visited: &mut Vec<TraitId>,
) -> Option<FieldId> {
    if visited.contains(&trait_id) {
        return None;
    }
    visited.push(trait_id);
    if let Some(fid) = field_id_in_set(interner.trait_fields(trait_id), name, interner) {
        return Some(fid);
    }
    for sub_sym in interner.trait_composed_traits(trait_id) {
        if let Some(sub_id) = resolve_trait_name(*sub_sym, scope)
            && let Some(fid) = trait_contributed_field(sub_id, name, scope, interner, visited)
        {
            return Some(fid);
        }
    }
    None
}

/// The lifted type of a resolved field id; [`Ty::Unknown`] (fail-soft) when the
/// table has no entry (an unsupported type-shape lift — e.g. a generic record's
/// own type parameter, which records do not yet allocate vars for).
pub(crate) fn field_type_of_id(field_id: FieldId, field_types: &FieldTypeTable) -> Ty {
    field_types
        .type_of(field_id)
        .cloned()
        .unwrap_or(Ty::Unknown)
}

/// Resolve `name` against the traits a symbolic `var` is bound to by the
/// enclosing fn's `where`-clause — the `where E is Error { e.hint }` case. A
/// hit is [`Found`](FieldOutcome::Found); a `var` with at least one trait bound
/// but no matching field is [`Missing`](FieldOutcome::Missing) (E0718); a `var`
/// with no bounds carries no field surface, so [`Opaque`](FieldOutcome::Opaque).
fn field_in_bound_traits(
    var: TypeVarId,
    name: Symbol,
    scope: &ModuleScope,
    caller_predicates: &[Predicate],
    field_types: &FieldTypeTable,
    interner: &Interner,
) -> FieldOutcome {
    let mut had_bound = false;
    let mut visited = Vec::new();
    for pred in caller_predicates {
        if pred.var == var
            && let PredicateBound::Trait(trait_id) = pred.bound
        {
            had_bound = true;
            // Walk the bound trait *and the traits it composes* — `where E is
            // Error` sees `Error`'s own fields and any field-bearing trait
            // `Error` composes (`e.line` when `Error composes Located`).
            if let Some(fid) =
                trait_contributed_field(trait_id, name, scope, interner, &mut visited)
            {
                return FieldOutcome::Found(field_type_of_id(fid, field_types));
            }
        }
    }
    if had_bound {
        FieldOutcome::Missing
    } else {
        FieldOutcome::Opaque
    }
}

/// Find `name` in a field-id list, returning its [`FieldId`].
fn field_id_in_set(field_ids: &[FieldId], name: Symbol, interner: &Interner) -> Option<FieldId> {
    field_ids
        .iter()
        .copied()
        .find(|fid| interner.field_data(*fid).name == name)
}

/// Resolve an interned trait **head name** to its [`TraitId`] via module scope.
/// `None` for a name that resolves to a non-trait or to nothing (fail-soft,
/// mirroring the lift's unknown-head handling).
fn resolve_trait_name(sym: Symbol, scope: &ModuleScope) -> Option<TraitId> {
    match scope.lookup(sym)?.item {
        ItemRef::Trait(id) => Some(id),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ConstValue;
    use ck_hir::{ModuleData, TypeData};
    use ck_span::{BytePos, FileId, Span};

    fn span() -> Span {
        Span::new(FileId(0), BytePos(0), BytePos(0))
    }

    fn empty_scope(interner: &mut Interner) -> ModuleScope {
        let m = interner.intern("M");
        let module = interner.alloc_module(ModuleData {
            name: m,
            span: span(),
        });
        ModuleScope::new(module)
    }

    /// A positional tuple carries NO field surface — any name is E0718
    /// (`Missing`), never the old silent `Opaque`/`Unknown` (debts #23/P17).
    #[test]
    fn positional_tuple_field_access_is_missing() {
        let mut interner = Interner::new();
        let scope = empty_scope(&mut interner);
        let ft = FieldTypeTable::new();
        let recv = Ty::tuple(vec![Ty::Unit, Ty::Nothing]);
        let name = interner.intern("anything");
        assert!(matches!(
            read_field(&recv, name, &scope, &ft, &[], &interner),
            FieldOutcome::Missing
        ));
    }

    /// A named tuple resolves the accessed name against its labels — a hit types
    /// the component, a miss is E0718 (`Missing`).
    #[test]
    fn named_tuple_field_access_hits_by_label() {
        let mut interner = Interner::new();
        let scope = empty_scope(&mut interner);
        let ft = FieldTypeTable::new();
        let size = interner.intern("size");
        let position = interner.intern("position");
        let missing = interner.intern("nope");
        let recv = Ty::named_tuple(vec![(position, Ty::Unit), (size, Ty::Nothing)]);
        // A label hit yields the component type.
        assert!(matches!(
            read_field(&recv, size, &scope, &ft, &[], &interner),
            FieldOutcome::Found(Ty::Nothing)
        ));
        // A label miss is E0718.
        assert!(matches!(
            read_field(&recv, missing, &scope, &ft, &[], &interner),
            FieldOutcome::Missing
        ));
    }

    /// The parameter-as-value-field read (`s.size` on a `String<64>`): a value
    /// parameter in a nominal's `args` is a readable field, resolved by its
    /// interned name (ONE generic law — no `== "size"` probe). A genuinely
    /// missing name still misses.
    #[test]
    fn value_parameter_reads_as_a_field() {
        let mut interner = Interner::new();
        let scope = empty_scope(&mut interner);
        let ft = FieldTypeTable::new();
        // A `String`-shaped nominal carrying `Ty::Value { name: size, ty: Size }`
        // as its sole type argument — the shape the lift threads for `String<64>`.
        let size = interner.intern("size");
        let size_ty_name = interner.intern("Size");
        let size_id = interner.alloc_type(TypeData {
            name: size_ty_name,
            span: span(),
        });
        let str_name = interner.intern("Str");
        let str_id = interner.alloc_type(TypeData {
            name: str_name,
            span: span(),
        });
        let declared = Ty::nominal(size_id, Vec::new());
        let recv = Ty::Nominal {
            id: str_id,
            args: vec![Ty::Value {
                name: size,
                ty: Box::new(declared.clone()),
                value: ConstValue::Int(64),
            }],
        };
        // `s.size` yields the parameter's DECLARED type (`Size`), and the
        // literal rides beside it for lowering to fold (ruling 3).
        match read_field(&recv, size, &scope, &ft, &[], &interner) {
            FieldOutcome::Bound(ty, value) => {
                assert_eq!(ty, declared);
                assert_eq!(value, 64);
            }
            _ => panic!("expected Bound(Size, 64)"),
        }
        // A genuinely-missing name still misses (E0718).
        let missing = interner.intern("bogus");
        assert!(matches!(
            read_field(&recv, missing, &scope, &ft, &[], &interner),
            FieldOutcome::Missing
        ));
    }

    /// The reserved rep accessor of the newtype convention: `v.value` on a
    /// `newtype` reads its representation as the [`Ty::NamedTuple`] built from
    /// the components N1 registered (`newtype_reps`), each typed by the
    /// field-type table — so `s.value.len` chains through named-tuple
    /// projection. The reservation is by the single spelling `value`, applied to
    /// any newtype (no per-type probe); a rep-less nominal or any other name
    /// falls through, and (crucially) a *record* — even one with a field named
    /// `value` — is untouched by the reservation.
    #[test]
    fn newtype_value_reads_the_rep_named_tuple() {
        use ck_hir::FieldData;

        let mut interner = Interner::new();
        let scope = empty_scope(&mut interner);
        let mut ft = FieldTypeTable::new();

        // Two DISTINCT rep component types so the label→type mapping is checked.
        let usize_name = interner.intern("usize");
        let usize_id = interner.alloc_type(TypeData {
            name: usize_name,
            span: span(),
        });
        let char_name = interner.intern("Char");
        let char_id = interner.alloc_type(TypeData {
            name: char_name,
            span: span(),
        });
        let pos_ty = Ty::nominal(usize_id, Vec::new());
        let len_ty = Ty::nominal(char_id, Vec::new());

        // The newtype `Str = (| position: usize, len: Char |)` and its two rep
        // component field-ids, typed in the table exactly as `build_field_types`
        // would.
        let position = interner.intern("position");
        let len = interner.intern("len");
        let str_name = interner.intern("Str");
        let str_id = interner.alloc_type(TypeData {
            name: str_name,
            span: span(),
        });
        let pos_fid = interner.alloc_field(FieldData {
            name: position,
            span: span(),
            has_default: false,
        });
        let len_fid = interner.alloc_field(FieldData {
            name: len,
            span: span(),
            has_default: false,
        });
        interner.register_newtype_rep(str_id, vec![pos_fid, len_fid]);
        ft.insert_for_test(pos_fid, pos_ty.clone());
        ft.insert_for_test(len_fid, len_ty.clone());

        let recv = Ty::nominal(str_id, Vec::new());
        let value = interner.intern("value");

        // `s.value` is the rep named tuple, labels mapped to their component types.
        match read_field(&recv, value, &scope, &ft, &[], &interner) {
            FieldOutcome::Found(Ty::NamedTuple(components)) => {
                assert_eq!(components, vec![(position, pos_ty), (len, len_ty)]);
            }
            other => panic!("expected Found(NamedTuple), got {:?}", ExpectDbg(&other)),
        }

        // A rep-less nominal (a record) has no rep — `.value` on it is an
        // ordinary unknown field (Missing), so records are untouched.
        let point_name = interner.intern("Point");
        let rec_id = interner.alloc_type(TypeData {
            name: point_name,
            span: span(),
        });
        interner.register_record_fields(rec_id, Vec::new());
        let rec_recv = Ty::nominal(rec_id, Vec::new());
        assert!(matches!(
            read_field(&rec_recv, value, &scope, &ft, &[], &interner),
            FieldOutcome::Missing
        ));

        // On the newtype, a non-`value` name is NOT the rep accessor — it falls
        // through to the ordinary lookups (Missing here, E0718).
        let other = interner.intern("nope");
        assert!(matches!(
            read_field(&recv, other, &scope, &ft, &[], &interner),
            FieldOutcome::Missing
        ));
    }

    /// Tiny debug shim: [`FieldOutcome`] holds a [`Ty`] (no `Debug`), so render
    /// the discriminant for a test panic message without deriving `Debug` on it.
    struct ExpectDbg<'a>(&'a FieldOutcome);
    impl std::fmt::Debug for ExpectDbg<'_> {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self.0 {
                FieldOutcome::Found(_) => f.write_str("Found(<non-named-tuple>)"),
                FieldOutcome::Bound(..) => f.write_str("Bound"),
                FieldOutcome::SigBound(..) => f.write_str("SigBound"),
                FieldOutcome::BinderBound(..) => f.write_str("BinderBound"),
                FieldOutcome::Missing => f.write_str("Missing"),
                FieldOutcome::Opaque => f.write_str("Opaque"),
            }
        }
    }
}
