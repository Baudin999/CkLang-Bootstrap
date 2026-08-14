//! The **recursive size walker** — `type_size`'s engine, split from
//! `arena_size/mod.rs` for the R3 per-file line cap (its siblings `frame`,
//! `assembly` and `interner_layout` are the same shape: one unit per file).
//!
//! One law per `Ty` shape and no other: a zero-size type is zero, a scalar is
//! its declared width, a record is the Σ of its fields, a union is
//! `max(cases) + tag`, and anything whose width the walk cannot READ off the
//! declaration is reported as an [`UnboundedComponent`] carrying a path and a
//! reason — never defaulted, never guessed.

use ck_hir::TypeId;

use crate::Ty;

use super::{
    TAG_BYTES, TypeLayout, TypeSize, UnboundedReason, component, join_path, unsizable,
    written_bound,
};

/// The recursive size walker. `stack` holds the nominal ids currently being
/// expanded so a self-referential type is detected (and reported unbounded)
/// rather than recursing forever.
pub(super) struct Calc<'a, L: TypeLayout> {
    pub(super) layout: &'a L,
    pub(super) stack: Vec<TypeId>,
}

impl<L: TypeLayout> Calc<'_, L> {
    /// Size `ty`, tagging any unbounded component with `path`.
    pub(super) fn walk(&mut self, path: &str, ty: &Ty) -> TypeSize {
        match ty {
            // Zero-size types: the one-value `Unit` and the uninhabited `Nothing`
            // carry no data. A compile-time value argument is not stored.
            Ty::Unit | Ty::Nothing | Ty::Value { .. } => TypeSize::default(),
            Ty::Var(_) => unsizable(path, "?", UnboundedReason::GenericParam),
            Ty::Unknown => unsizable(path, "_", UnboundedReason::UnknownType),
            Ty::Fn { .. } => unsizable(path, "Fn", UnboundedReason::Opaque),
            Ty::Existential(_) => unsizable(path, "Error", UnboundedReason::Opaque),
            // An actor reference is a runtime handle whose storage story is
            // MA4's (nothing constructs one yet) — honestly opaque, not a guess.
            Ty::Union(members) => self.walk_union(path, members),
            Ty::Tuple(components) => self.walk_tuple(path, components),
            // A named tuple is the same contiguous **product** as an unnamed
            // one — the labels are cosmetic to layout — so it sizes as the Σ of
            // its components, keyed on the label for the unbounded-path report.
            Ty::NamedTuple(components) => self.walk_named_tuple(path, components),
            // A **scalar leaf** nominal is its repr's fixed machine width;
            // every other nominal dispatches on the layout facts, and a
            // `newtype` that spells a representation is sized off THAT
            // declaration ([`Self::walk_nominal`]) — no type is named here.
            Ty::Nominal { id, args } => match self.layout.leaf_width(*id) {
                Some(width) => TypeSize::bounded(width),
                None => self.walk_nominal(path, *id, args),
            },
        }
    }

    /// A structural tuple is a **product**: its size is the Σ of its components'
    /// sizes (contrast [`Self::walk_union`], which takes the max — a union's
    /// cases share one region, a tuple's components are contiguous, like a
    /// record's fields). Any unbounded component surfaces.
    fn walk_tuple(&mut self, path: &str, components: &[Ty]) -> TypeSize {
        let mut out = TypeSize::default();
        for (i, c) in components.iter().enumerate() {
            let child = join_path(path, &format!("{i}"));
            out.combine(self.walk(&child, c));
        }
        out
    }

    /// A **named** tuple is the same contiguous product as [`Self::walk_tuple`]
    /// — the labels are cosmetic to layout — so the size is the Σ of its
    /// components' sizes. The unbounded-path breadcrumb keys positionally (the
    /// layout facts carry no name resolver, and the label does not change the
    /// size), matching the positional `Ty::Tuple` walk.
    fn walk_named_tuple(&mut self, path: &str, components: &[(ck_hir::Symbol, Ty)]) -> TypeSize {
        let mut out = TypeSize::default();
        for (i, (_, c)) in components.iter().enumerate() {
            let child = join_path(path, &format!("{i}"));
            out.combine(self.walk(&child, c));
        }
        out
    }

    /// A tagged union: one tag word + the **max** of the members' payload sizes
    /// (never the sum — the cases share the region). Every member's unbounded
    /// components surface (any unbounded member ⇒ the union is unbounded).
    fn walk_union(&mut self, path: &str, members: &[Ty]) -> TypeSize {
        let mut out = TypeSize::bounded(TAG_BYTES);
        let mut max_payload = 0u64;
        for m in members {
            let sub = self.walk_member(path, m);
            max_payload = max_payload.max(sub.bounded_bytes);
            out.unbounded.extend(sub.unbounded);
        }
        out.bounded_bytes = out.bounded_bytes.saturating_add(max_payload);
        out
    }

    /// Size one union member in **payload mode**: a variant member contributes
    /// only its payload (the union already counts the shared tag); any other
    /// member (a plain record, a scalar) contributes its full size.
    fn walk_member(&mut self, path: &str, ty: &Ty) -> TypeSize {
        if let Ty::Nominal { id, args } = ty
            && let Some(arity) = self.layout.variant_arity(*id)
        {
            return self.walk_variant_payload(path, *id, args, arity);
        }
        self.walk(path, ty)
    }

    /// A nominal type: a bounded `List`, a standalone `data` variant value, a
    /// record, a **`newtype` that spells a representation**, or an **opaque**
    /// nominal — dispatched on the layout facts.
    ///
    /// The descriptor arm is the ONE declaration-read law, applied to every
    /// `newtype` rather than to the three the compiler happens to know by id:
    /// `String`, `List` and `EmptyString` all spell
    /// `(| position: usize, len: usize |)` and are 16 bytes for that reason, and
    /// `Geo`'s `(| lat: f64, lon: f64 |)` is 16 bytes for the same reason with
    /// different slots. Before it, only the well-known ids reached
    /// [`Self::descriptor_size`] and every other rep-bearing `newtype` fell to
    /// the opaque arm below — which is how `Geo` reported unbounded while
    /// `record_abi` gave it a 16-byte flat layout.
    ///
    /// The final arm is the honesty guard (adversarial-review Finding 1): a
    /// nominal that is not a list, not a variant, not a **declared record**, and
    /// spells no representation (a bare `newtype` like `Map`/`Set`, a `type`
    /// alias, a `data` parent, or any unrecognised resolved type) has no
    /// calculable layout here. It is reported [`UnboundedReason::Opaque`] —
    /// never sized to a fabricated `0`, which would silently under-count the
    /// arena. A declared record with zero fields still legitimately sizes to `0`
    /// via [`Self::walk_record`].
    fn walk_nominal(&mut self, path: &str, id: TypeId, args: &[Ty]) -> TypeSize {
        if self.layout.is_list(id) {
            return self.walk_list(path, id, args);
        }
        if let Some(arity) = self.layout.variant_arity(id) {
            // A standalone variant value carries its own tag word + payload.
            let mut out = TypeSize::bounded(TAG_BYTES);
            out.combine(self.walk_variant_payload(path, id, args, arity));
            return out;
        }
        if self.layout.is_record(id) {
            return self.walk_record(path, id);
        }
        if let Some(mut descriptor) = self.descriptor_size(path, id) {
            // A non-empty `String`'s BYTES live elsewhere in the region, so the
            // descriptor bounds only the `(position, len)` handle — but the
            // declaration DOES spell the content's extent, and this is where it
            // is read. `Types.ck`: `newtype String<size: Size> = (| position,
            // len |) composes Sized<String, size>`, and `Sized`'s contract is
            // "size_of = size, by construction". `size` is therefore the
            // content's maximum in bytes, exactly as `N` is `List<T, N>`'s
            // element count — the same written-bound shape, read by the same
            // [`written_bound`].
            //
            // Bare `String` carries the bound too: `type String = String<64>`
            // is a LOCKED same-name alias (docs/values.md, owner 2026-07-11),
            // so the resolver hands this walk `Int(64)` for an unadorned
            // `String`. There is no "unparameterized String" case to special-
            // case — only a String whose bound is not a written constant.
            //
            // `EmptyString` spells the same two words and has no content, so it
            // needs no such row and is not recognised here at all.
            if self.layout.is_string(id) {
                match written_bound(args) {
                    Some(n) => {
                        descriptor.bounded_bytes = descriptor.bounded_bytes.saturating_add(n);
                    }
                    // The bound is not a written constant — a `size` parameter
                    // still generic at this walk. Honest over a number: no
                    // arithmetic is invented for it.
                    None => descriptor.unbounded.push(component(
                        path,
                        "String",
                        UnboundedReason::StringContent,
                    )),
                }
            }
            return descriptor;
        }
        // Not a list, not a variant, not a declared record, no declared
        // representation: an opaque nominal. Honest over a number — reported
        // unbounded, never a fabricated 0.
        let label = self.layout.type_name(id);
        unsizable(path, &label, UnboundedReason::Opaque)
    }

    /// The payload bytes of a variant (no tag): Σ of the positional payload
    /// slots. A payload-free variant (arity 0) is zero; a named-payload variant
    /// (arity > 0 with no positional types collected) is reported unbounded.
    fn walk_variant_payload(
        &mut self,
        path: &str,
        id: TypeId,
        args: &[Ty],
        arity: usize,
    ) -> TypeSize {
        if arity == 0 {
            return TypeSize::default();
        }
        let payloads = self.layout.variant_payload(id, args);
        if payloads.len() != arity {
            // Named-payload variants are not yet representable (their field types
            // are not collected). Honest report, not a guess.
            let label = self.layout.type_name(id);
            return unsizable(path, &label, UnboundedReason::NamedPayloadVariant);
        }
        if self.stack.contains(&id) {
            let label = self.layout.type_name(id);
            return unsizable(path, &label, UnboundedReason::Recursive);
        }
        self.stack.push(id);
        let name = self.layout.type_name(id);
        let mut out = TypeSize::default();
        for (i, p) in payloads.iter().enumerate() {
            let child = join_path(path, &format!("{name}.{i}"));
            out.combine(self.walk(&child, p));
        }
        self.stack.pop();
        out
    }

    /// A **declared** record (guarded by [`TypeLayout::is_record`] in
    /// [`Self::walk_nominal`]): Σ of its fields' sizes. A self-referential
    /// record (already on the expansion stack) is reported unbounded rather than
    /// looping. A declared record with no fields is genuinely zero bytes
    /// (header-less static frame layout) — distinct from an opaque nominal,
    /// which never reaches here.
    fn walk_record(&mut self, path: &str, id: TypeId) -> TypeSize {
        if self.stack.contains(&id) {
            let label = self.layout.type_name(id);
            return unsizable(path, &label, UnboundedReason::Recursive);
        }
        self.stack.push(id);
        let mut out = TypeSize::default();
        for (name, ty) in self.layout.record_fields(id) {
            let child = join_path(path, &name);
            out.combine(self.walk(&child, &ty));
        }
        self.stack.pop();
        out
    }

    /// The size of a `newtype`'s **declared representation** — Σ of the
    /// components [`TypeLayout::newtype_rep`] reports, walked by the same rules
    /// as any other component. `None` when `id` declares no representation.
    ///
    /// This is where `String`'s and `List`'s descriptor widths come from, and
    /// the reason neither has a constant: `Types.ck` declares both
    /// `= (| position: usize, len: usize |)`, so both read the same two `usize`
    /// leaves off the same table and cannot disagree with each other, with the
    /// declaration, or with the crossing layout codegen builds from it.
    fn descriptor_size(&mut self, path: &str, id: TypeId) -> Option<TypeSize> {
        let components = self.layout.newtype_rep(id);
        if components.is_empty() {
            return None;
        }
        // A representation naming its own type would not terminate; the same
        // expansion stack that guards records guards it.
        if self.stack.contains(&id) {
            let label = self.layout.type_name(id);
            return Some(unsizable(path, &label, UnboundedReason::Recursive));
        }
        self.stack.push(id);
        let mut out = TypeSize::default();
        for (name, ty) in components {
            let child = join_path(path, &name);
            out.combine(self.walk(&child, &ty));
        }
        self.stack.pop();
        Some(out)
    }

    /// A bounded `List<T, N>`: its **descriptor** + `N × stride(T)`. `stride(T)`
    /// is the element's full footprint. The descriptor is the
    /// `(position, len)` pair `Types.ck` declares — the byte-identical twin of
    /// `String`'s, read off the declaration ([`Self::descriptor_size`]), never a
    /// buffer-pointer word: a list value carries its `len`, which is what makes
    /// it a value rather than an address. A `List<T>` with no `N` value argument
    /// (or with no element) is reported unbounded (its descriptor stays
    /// counted).
    fn walk_list(&mut self, path: &str, id: TypeId, args: &[Ty]) -> TypeSize {
        let elem = args.iter().find(|a| !matches!(a, Ty::Value { .. }));
        let bound = written_bound(args);
        let label = self.layout.type_name(id);
        let Some(elem) = elem else {
            return unsizable(path, &label, UnboundedReason::ListWithoutBound);
        };
        let Some(descriptor) = self.descriptor_size(path, id) else {
            // No declared representation reached. Honest over a number.
            return unsizable(path, &label, UnboundedReason::Opaque);
        };
        let Some(n) = bound else {
            let mut out = descriptor;
            out.unbounded
                .push(component(path, &label, UnboundedReason::ListWithoutBound));
            return out;
        };
        let stride = self.walk(&join_path(path, "[]"), elem);
        let mut out = descriptor;
        out.bounded_bytes = out
            .bounded_bytes
            .saturating_add(n.saturating_mul(stride.bounded_bytes));
        // The element type's unbounded parts propagate (e.g. `List<String, N>`
        // has N bounded handles but unbounded character content).
        out.unbounded.extend(stride.unbounded);
        out
    }
}
