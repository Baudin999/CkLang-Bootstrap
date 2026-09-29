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
use crate::const_value::ConstValue;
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

/// The fixed capacity of a [`SlotKey`]'s concrete-tag list — how many of an input
/// position's immediate value arguments may act as key discriminants. Bounded,
/// like everything else: a nominal beyond this many tag arguments does not
/// discriminate on the excess (a limit no realistic tag-parameterized value type
/// reaches — `Money<USD>` has one). Arguments past it fall to wildcard.
const TAG_BUCKET: usize = 4;

/// One input position's key: its **head constructor** plus the **concrete tags**
/// of its immediate value arguments (`plan_coherence §1b`).
///
/// `head` is the nominal constructor (`Money<USD>` → `Money`); `tags[i]` is
/// `Some(variant_id)` when the head's `i`-th immediate argument is a concrete
/// nullary-variant **tag** ([`ConstValue::Tag`] — `USD`), and `None` for every
/// **wildcard** argument: a size/binder value ([`ConstValue::Int`] /
/// [`ConstValue::Sym`] — `String<sa>`, `List<Int, 12>`) or a type argument. So
/// `Money<USD>` and `Money<EUR>` share the head `Money` but carry distinct tags
/// (`plan_coherence §1b`: a concrete tag is a discriminant), while every size of
/// `String<sa>` collapses to the one head-only slot (the size wildcarded).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct SlotKey {
    head: TypeId,
    tags: [Option<TypeId>; TAG_BUCKET],
}

impl SlotKey {
    /// A head-only slot — no discriminated tags. The single-subject probe
    /// ([`crate::ProjectCoherenceTable::impl_of`]) and the derive registration
    /// build this from a bare [`TypeId`] (there are no value arguments to key on).
    pub(crate) fn head_only(head: TypeId) -> Self {
        Self {
            head,
            tags: [None; TAG_BUCKET],
        }
    }

    /// The head constructor of this slot — the implementing type the E0709
    /// message names (`Money` for `Money<USD>`).
    pub(crate) fn head(&self) -> TypeId {
        self.head
    }
}

/// The [`SlotKey`] of one input-position type: the nominal head plus the concrete
/// tags of its immediate value arguments. `None` for a type with no nominal head
/// (a bare impl-generic `Ty::Var`, a union, …) — fully wildcarded, drops the row
/// (mirroring the old "unresolvable subject → no row" fail-soft).
pub(crate) fn slot_key(ty: &Ty) -> Option<SlotKey> {
    let Ty::Nominal { id, args } = ty else {
        return None;
    };
    let mut tags = [None; TAG_BUCKET];
    for (tag, arg) in tags.iter_mut().zip(args) {
        *tag = tag_of_arg(arg);
    }
    Some(SlotKey { head: *id, tags })
}

/// The concrete-tag discriminant of one immediate type argument: `Some(id)` for a
/// [`ConstValue::Tag`] value argument (`USD`), `None` for everything else — a
/// size/binder value ([`Int`](ConstValue::Int)/[`Sym`](ConstValue::Sym)) or a
/// type argument, all wildcarded so a size-generic impl keeps one row.
fn tag_of_arg(arg: &Ty) -> Option<TypeId> {
    match arg {
        Ty::Value {
            value: ConstValue::Tag(id),
            ..
        } => Some(*id),
        _ => None,
    }
}

/// The **input-position key** of a coherence row: the bounded, ordered list of the
/// [`SlotKey`]s filling a trait's INPUT positions (`plan_traits §1a`,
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
/// Stored in a fixed `[Option<SlotKey>; 8]` bucket. Two keys are equal iff they
/// have the same length and the same [`SlotKey`]s in order — so `Add<i8, i8, i8>`
/// (key `[i8, i8]`) and `Add<i8, f32, f32>` (key `[i8, f32]`) are **distinct
/// rows**, and `Add<Money<USD>, …>` and `Add<Money<EUR>, …>` are **distinct
/// rows** (same `Money` head, distinct tags — `plan_coherence §1b`), while every
/// `Concat<String<sa>, …>` size collapses to one row (the size wildcarded).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct TypeArity {
    slots: [Option<SlotKey>; TYPE_ARITY_BUCKET],
    len: u8,
}

impl TypeArity {
    /// Build a key from an ordered input-position [`SlotKey`] list, or `None` when
    /// the input arity exceeds [`MAX_INPUT_ARITY`] (the caller diagnoses E0744 and
    /// drops the row). The general constructor — the population and read paths
    /// both project their positions to [`SlotKey`]s ([`slot_key`]) and build here.
    pub(crate) fn from_slot_keys(keys: &[SlotKey]) -> Option<Self> {
        if keys.len() > MAX_INPUT_ARITY {
            return None;
        }
        let mut slots = [None; TYPE_ARITY_BUCKET];
        for (slot, &key) in slots.iter_mut().zip(keys) {
            *slot = Some(key);
        }
        // Reason: the `MAX_INPUT_ARITY` guard above caps `keys.len()` at 6,
        // so the `u8` narrowing is provably lossless.
        #[allow(clippy::cast_possible_truncation)]
        Some(Self {
            slots,
            len: keys.len() as u8,
        })
    }

    /// Build a key from an ordered input-position `TypeId` list — the head-only
    /// convenience for probes and registrations with no value arguments to key on
    /// (the single-subject probe, an auto-derive row). Each `TypeId` becomes a
    /// [`SlotKey::head_only`].
    pub(crate) fn from_ids(ids: &[TypeId]) -> Option<Self> {
        let keys: Vec<SlotKey> = ids.iter().copied().map(SlotKey::head_only).collect();
        Self::from_slot_keys(&keys)
    }

    /// Whether `id` fills the **head** of any input slot — the looser candidate
    /// pre-filter [`crate::ProjectCoherenceTable::traits_for`] reads (a type
    /// participating in *any* input position of a trait is a method candidate).
    /// Tags never widen this: a type is a candidate by its head constructor.
    pub(crate) fn contains(&self, id: TypeId) -> bool {
        self.slots[..self.len as usize]
            .iter()
            .any(|s| s.is_some_and(|k| k.head == id))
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

/// Project the [`SlotKey`]s of `type_args` at the given input positions, in
/// position order. `None` if any position is out of range or its type argument
/// has no nominal head (a bare impl-generic `Ty::Var`, fully wildcarded) — a
/// fail-soft that drops the whole row, mirroring the old "unresolvable subject →
/// no row" behavior. Each slot carries the head constructor plus the concrete
/// tags of that position's value arguments (`plan_coherence §1b`).
pub(crate) fn input_slot_keys(type_args: &[Ty], input_positions: &[usize]) -> Option<Vec<SlotKey>> {
    input_positions
        .iter()
        .map(|&i| type_args.get(i).and_then(slot_key))
        .collect()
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
                own_binders: Vec::new(),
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
                own_binders: Vec::new(),
            },
        );
        assert_eq!(trait_input_positions(&methods, add), vec![0, 1]);
        assert_eq!(trait_input_positions(&methods, convert), vec![0]);
        // A trait the pass never saw falls back to the classic single subject.
        let unseen = mk(&mut interner, "Marker");
        assert_eq!(trait_input_positions(&methods, unseen), vec![0]);
    }

    /// Wildcard depth (`plan_coherence §1b`): the key slot is the **head
    /// constructor** with **concrete tags** discriminated and every size/binder
    /// wildcarded. `String<sa>` (a symbolic size) keys as head `String`, no tag;
    /// `Money<USD>` keys as head `Money` plus the `USD` tag; a bare impl-generic
    /// `Ty::Var` has no head and drops the position.
    #[test]
    fn slot_key_discriminates_tags_and_wildcards_sizes() {
        use crate::const_value::{ConstExpr, ConstValue};
        use ck_hir::Symbol;
        let name = Symbol(0);
        let string = TypeId(7);
        let money = TypeId(11);
        let (usd, eur) = (TypeId(20), TypeId(21));
        let currency = TypeId(19);
        // `String<sa>` — the symbolic size is wildcarded: head `String`, no tag.
        let string_sa = Ty::Nominal {
            id: string,
            args: vec![Ty::Value {
                name,
                ty: Box::new(Ty::Unknown),
                value: ConstValue::Sym(ConstExpr::Param(name)),
            }],
        };
        let sa_slot = slot_key(&string_sa).expect("String<sa> has a head");
        assert_eq!(sa_slot, SlotKey::head_only(string));
        // `Money<USD>` and `Money<EUR>` — same head, distinct tags → distinct slots.
        let money_tag = |tag: TypeId| Ty::Nominal {
            id: money,
            args: vec![Ty::Value {
                name,
                ty: Box::new(Ty::nominal(currency, Vec::new())),
                value: ConstValue::Tag(tag),
            }],
        };
        let usd_slot = slot_key(&money_tag(usd)).expect("Money<USD> has a head");
        let eur_slot = slot_key(&money_tag(eur)).expect("Money<EUR> has a head");
        assert_ne!(usd_slot, eur_slot, "distinct tags are distinct slots");
        assert_ne!(
            usd_slot,
            SlotKey::head_only(money),
            "a tag is not head-only"
        );
        // A lone impl-generic parameter has no head constructor.
        assert_eq!(slot_key(&Ty::Var(TypeVarId(9))), None);
        // `input_slot_keys` drops the whole row if any input position lacks a head.
        assert_eq!(
            input_slot_keys(&[money_tag(usd), Ty::Var(TypeVarId(9))], &[0, 1]),
            None
        );
        assert_eq!(
            input_slot_keys(&[money_tag(usd)], &[0]),
            Some(vec![usd_slot])
        );
    }

    /// Debt #32 — the **read probe** discriminates tags. A binary-`Add` probe
    /// hashes on `TypeArity::from_slot_keys(inputs)` (exactly what
    /// [`crate::ProjectCoherenceTable::impl_for_inputs`] does), so a `Money<USD>`
    /// operand pair keys distinctly from a `Money<EUR>` pair and from a bare
    /// head-only `Money` pair — the same-key hits, the distinct-keys miss. This is
    /// the dispatch counterpart to the population proof in `tests/coherence_arity`.
    #[test]
    fn read_probe_key_discriminates_tag_pairs() {
        use crate::const_value::ConstValue;
        use ck_hir::Symbol;
        let money = TypeId(11);
        let currency = TypeId(19);
        let (usd, eur) = (TypeId(20), TypeId(21));
        let money_tag = |tag: TypeId| {
            slot_key(&Ty::Nominal {
                id: money,
                args: vec![Ty::Value {
                    name: Symbol(0),
                    ty: Box::new(Ty::nominal(currency, Vec::new())),
                    value: ConstValue::Tag(tag),
                }],
            })
            .unwrap()
        };
        let (usd_s, eur_s) = (money_tag(usd), money_tag(eur));
        let head = SlotKey::head_only(money);
        let key = |a, b| TypeArity::from_slot_keys(&[a, b]).unwrap();
        // Same key → same row (a probe hits); distinct keys → distinct rows (miss).
        assert_eq!(key(usd_s, usd_s), key(usd_s, usd_s));
        assert_ne!(key(usd_s, usd_s), key(eur_s, eur_s));
        assert_ne!(key(usd_s, usd_s), key(usd_s, eur_s));
        assert_ne!(key(usd_s, usd_s), key(head, head));
    }
}
