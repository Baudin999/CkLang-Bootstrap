//! The coherence-row **input-position key** — [`TypeArity`] and the pure
//! functions that derive it (`plan_traits §1a`, `plan_coherence §1`).
//!
//! Split out of [`crate::coherence`] so the table (population, readers, E0709)
//! and the key's own type + derivation each stay under the R3 file cap. The key
//! is the bounded, ordered list of the head `TypeId`s filling a trait's INPUT
//! positions; everything here is the machinery that projects those positions out
//! of a trait's method signatures and an impl head's type arguments.

use ck_hir::{TraitId, TypeId};

use crate::Ty;
use crate::TypeVarId;
use crate::trait_methods::TraitMethodTable;

/// The maximum number of **input** positions a trait's coherence key may carry
/// (`plan_traits §1a`): the bounded-everything lock applied to the key. A trait
/// whose input arity exceeds this is a hard compile error (**E0744**).
pub(crate) const MAX_INPUT_ARITY: usize = 6;

/// The fixed capacity of a [`TypeArity`] bucket — the next power of two at or
/// above [`MAX_INPUT_ARITY`] (`2^k = 8`, owner lock). The key lives in a
/// fixed-capacity array, never an unbounded `Vec`, so the key's *identity* is
/// bounded like every other CkLang collection.
const TYPE_ARITY_BUCKET: usize = 8;

/// The **input-position key** of a coherence row: the bounded, ordered list of
/// the head [`TypeId`]s filling a trait's INPUT positions (`plan_traits §1a`,
/// `plan_coherence §1`).
///
/// A parameter is a **key input** if it appears in an operand/parameter position
/// of the trait's method(s); an **output** if it appears only in the result. So a
/// relational/unary trait (`Ord<T>`, `Show<T>`, `Neg<T>`) fills **one** slot, a
/// binary-op trait (`Add<A, B, R>`) the operand **pair**, `Convert<From, To>` one
/// slot (`From`; `To` is output), an n-ary trait up to [`MAX_INPUT_ARITY`]. `R`
/// and every output-only parameter are **never** here — two impls with the same
/// inputs but a different output collide (**E0709**, an ambiguous result).
///
/// Stored in a fixed `[Option<TypeId>; 8]` bucket. Two keys are equal iff they
/// have the same length and the same head `TypeId`s in order — so `Add<i8, i8,
/// i8>` (key `[i8, i8]`) and `Add<i8, f32, f32>` (key `[i8, f32]`) are **distinct
/// rows**, no collision.
///
/// **Wildcard depth (`plan_coherence §1b`).** Each slot holds the **head
/// constructor** of the input position: `impl Concat<String<sa>, …>` keys as
/// `String` (the size parameter `sa` wildcarded — impl-generic params never spawn
/// per-value rows). A lone impl-generic parameter (a bare `Ty::Var`) has no head
/// and drops out (fully wildcarded). Concrete **tag** discrimination (`Money<USD>`
/// vs `Money<EUR>`, both currently keying as `Money`) needs the tag captured into
/// the slot — beyond the head `TypeId` the current representation supports;
/// deferred until currency/tag impls land.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct TypeArity {
    slots: [Option<TypeId>; TYPE_ARITY_BUCKET],
    len: u8,
}

impl TypeArity {
    /// Build a key from an ordered input-position `TypeId` list, or `None` when
    /// the input arity exceeds [`MAX_INPUT_ARITY`] (the caller diagnoses E0744 and
    /// drops the row).
    pub(crate) fn from_ids(ids: &[TypeId]) -> Option<Self> {
        if ids.len() > MAX_INPUT_ARITY {
            return None;
        }
        let mut slots = [None; TYPE_ARITY_BUCKET];
        for (slot, &id) in slots.iter_mut().zip(ids) {
            *slot = Some(id);
        }
        #[allow(clippy::cast_possible_truncation)]
        Some(Self {
            slots,
            len: ids.len() as u8,
        })
    }

    /// Whether `id` fills any input slot — the looser candidate pre-filter
    /// [`crate::ProjectCoherenceTable::traits_for`] reads (a type participating in
    /// *any* input position of a trait is a method candidate).
    pub(crate) fn contains(&self, id: TypeId) -> bool {
        self.slots[..self.len as usize].contains(&Some(id))
    }
}

/// The **input positions** of `trait_id` (`plan_traits §1a`): the indices into
/// the trait's type parameters whose var appears in some method's parameter
/// position (an operand). `R` and every output-only parameter — appearing only in
/// a `-> Ret` — are excluded. Derived from the front-loaded trait-method table.
///
/// Fallback: a trait with **no** derivable input position (a marker/field-only
/// trait the pass saw no method for, or a degenerate all-output trait) keys on
/// its first type argument — index `[0]` — preserving the classic single-subject
/// key so nothing that keyed before stops keying. A trait whose methods name
/// multiple input parameters widens to all of them.
pub(crate) fn trait_input_positions(
    trait_methods: &TraitMethodTable,
    trait_id: TraitId,
) -> Vec<usize> {
    let sigs = trait_methods.methods_of(trait_id);
    let Some(vars) = sigs.first().map(|s| &s.type_param_vars) else {
        return vec![0];
    };
    let positions: Vec<usize> = (0..vars.len())
        .filter(|&i| {
            let var = vars[i];
            sigs.iter()
                .any(|s| s.params.iter().any(|p| ty_mentions_var(p, var)))
        })
        .collect();
    if positions.is_empty() {
        vec![0]
    } else {
        positions
    }
}

/// Project the head `TypeId`s of `type_args` at the given input positions, in
/// position order. `None` if any position is out of range or its type argument
/// has no nominal head (a bare impl-generic `Ty::Var`, fully wildcarded) — a
/// fail-soft that drops the whole row, mirroring the old "unresolvable subject →
/// no row" behavior.
pub(crate) fn input_head_ids(type_args: &[Ty], input_positions: &[usize]) -> Option<Vec<TypeId>> {
    input_positions
        .iter()
        .map(|&i| type_args.get(i).and_then(head_type_id))
        .collect()
}

/// The head constructor [`TypeId`] of a type — a `Ty::Nominal`'s `id`. The key
/// stores this head (`String<sa>` → `String`, `plan_coherence §1b`); a non-nominal
/// (a bare `Ty::Var`, a union, …) has no head.
pub(crate) fn head_type_id(ty: &Ty) -> Option<TypeId> {
    match ty {
        Ty::Nominal { id, .. } => Some(*id),
        _ => None,
    }
}

/// Whether `var` appears anywhere in `ty` — bare (`Ty::Var(var)`) or nested in a
/// nominal's type arguments. The "appears in an operand position" test of
/// `plan_traits §1a`.
fn ty_mentions_var(ty: &Ty, var: TypeVarId) -> bool {
    match ty {
        Ty::Var(v) => *v == var,
        Ty::Nominal { args, .. } => args.iter().any(|a| ty_mentions_var(a, var)),
        Ty::Union(members) => members.iter().any(|m| ty_mentions_var(m, var)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_hir::{Interner, TraitData};
    use ck_span::{BytePos, FileId, Span};

    use crate::trait_methods::TraitMethodSig;

    fn span() -> Span {
        Span::new(FileId(0), BytePos(0), BytePos(0))
    }

    /// Distinct input tuples are distinct keys (the P4 shape): `Add<i8, i8>` and
    /// `Add<i8, f32>` never collide, and an over-`MAX` arity has no key at all.
    #[test]
    fn arity_key_identity_and_bound() {
        let (i8, i16, f32) = (TypeId(1), TypeId(2), TypeId(3));
        assert_eq!(
            TypeArity::from_ids(&[i8, i8]),
            TypeArity::from_ids(&[i8, i8])
        );
        assert_ne!(
            TypeArity::from_ids(&[i8, i8]),
            TypeArity::from_ids(&[i8, f32])
        );
        // A one-slot key and the first slot of a two-slot key are different keys.
        assert_ne!(TypeArity::from_ids(&[i8]), TypeArity::from_ids(&[i8, i16]));
        let k = TypeArity::from_ids(&[i8, f32]).expect("arity 2 keys");
        assert!(k.contains(i8) && k.contains(f32) && !k.contains(i16));
        // Six inputs key; seven is over the bound and yields no key (E0744 site).
        assert!(TypeArity::from_ids(&[i8; 6]).is_some());
        assert!(TypeArity::from_ids(&[i8; 7]).is_none());
    }

    /// Input-vs-output derivation: a param appearing in an operand position is an
    /// input; one appearing only in the result is not. `Add<A, B, R>` →
    /// positions `[0, 1]` (R excluded); `Convert<From, To>` → `[0]` (To excluded).
    #[test]
    fn input_positions_exclude_output_only_parameters() {
        let mut interner = Interner::new();
        let mk = |i: &mut Interner, n: &str| {
            let name = i.intern(n);
            i.alloc_trait(TraitData { name, span: span() })
        };
        let add = mk(&mut interner, "Add");
        let convert = mk(&mut interner, "Convert");
        let (a, b, r) = (TypeVarId(0), TypeVarId(1), TypeVarId(2));
        let (from, to) = (TypeVarId(3), TypeVarId(4));
        let mut methods = TraitMethodTable::new();
        // `fn add(a: A, b: B) -> R` — A, B input; R output-only.
        methods.insert_for_test(
            add,
            TraitMethodSig {
                name: interner.intern("add"),
                name_span: span(),
                params: vec![Ty::Var(a), Ty::Var(b)],
                ret: Ty::Var(r),
                primary_var: Some(a),
                type_param_vars: vec![a, b, r],
                recv_param_span: span(),
            },
        );
        // `fn into(t: From) -> To` — From input; To output-only.
        methods.insert_for_test(
            convert,
            TraitMethodSig {
                name: interner.intern("into"),
                name_span: span(),
                params: vec![Ty::Var(from)],
                ret: Ty::Var(to),
                primary_var: Some(from),
                type_param_vars: vec![from, to],
                recv_param_span: span(),
            },
        );
        assert_eq!(trait_input_positions(&methods, add), vec![0, 1]);
        assert_eq!(trait_input_positions(&methods, convert), vec![0]);
        // A trait the pass never saw falls back to the classic single subject.
        let unseen = mk(&mut interner, "Marker");
        assert_eq!(trait_input_positions(&methods, unseen), vec![0]);
    }

    /// Wildcard depth (`plan_coherence §1b`): the key slot is the **head
    /// constructor** — `String<sa>` keys as `String` (the size arg wildcarded) —
    /// while a bare impl-generic `Ty::Var` has no head and drops the position.
    #[test]
    fn head_extraction_is_the_constructor_wildcarding_arguments() {
        let string = TypeId(7);
        // `String<sa>` lifts to `Nominal { String, [<sa>] }`; the head is String
        // regardless of the (here symbolic) size argument.
        let string_sa = Ty::Nominal {
            id: string,
            args: vec![Ty::Var(TypeVarId(9))],
        };
        assert_eq!(head_type_id(&string_sa), Some(string));
        // A lone impl-generic parameter has no head constructor.
        assert_eq!(head_type_id(&Ty::Var(TypeVarId(9))), None);
        // `input_head_ids` drops the whole row if any input position lacks a head.
        assert_eq!(
            input_head_ids(&[string_sa.clone(), Ty::Var(TypeVarId(9))], &[0, 1]),
            None
        );
        assert_eq!(input_head_ids(&[string_sa], &[0]), Some(vec![string]));
    }
}
