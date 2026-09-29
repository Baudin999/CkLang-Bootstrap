//! [`Tables`] — the project-global type-check tables, in one place.
//!
//! Split out of `compile/mod.rs` (R3) when the size table joined the struct:
//! the file that *drives* the compile and the record of what the type stage
//! settled are two different things, and only one of them grows every time a
//! new project-global fact is added.
//!
//! Nothing here computes anything. Every field is filled by a named builder
//! (`typecheck::build_closure_tables` for the closure path,
//! `super::build_tables` for the single-file one) and read-only afterwards.

use std::collections::HashMap;

use ck_span::Span;
use ck_types::{
    FieldTypeTable, PayloadTypeTable, ProjectCoherenceTable, SignatureTable, TraitMethodTable,
};

use super::placement;

/// The project-global type-check tables `check_fn_body` consults, owned together
/// so they outlive the per-fn borrow of the interner. `pub(crate)` (LC1): the
/// lowering sites outside this module (`crate::user_fns`) re-run the body checker
/// against these tables to obtain the per-body `TypeckResults` they lower with.
///
/// `Default` so a caller that only needs a subset of the fields (`--mem`'s
/// [`super::mem::actor_arena_size`], which builds `field_types`/`payload_types`
/// but skips the full type-check cascade) can build a minimal instance to feed
/// [`super::seat_resolve::resolve_desugar_seats`] rather than re-deriving the
/// ABI layout table by a second route.
#[derive(Default)]
pub(crate) struct Tables {
    pub(crate) signatures: SignatureTable,
    pub(crate) coherence: ProjectCoherenceTable,
    pub(crate) trait_methods: TraitMethodTable,
    /// The const-eval body provider — the lowered impl / floor bodies a
    /// size-generic impl head's result arithmetic folds through (OQ#25). Empty
    /// unless the closure path builds it over the whole stdlib closure.
    pub(crate) const_eval: ck_types::ConstEvalBodies,
    pub(crate) field_types: FieldTypeTable,
    pub(crate) payload_types: PayloadTypeTable,
    /// Every DECLARED type application in the project, priced once — the
    /// owner's ruling that the project's tables carry the sizes of the types
    /// themselves, not only their shapes. A pure memo over the ONE size walk,
    /// keyed by `Ty` so `String<64>` and `String<128>` are two rows; built by
    /// `super::sizing::price_declared_types`, which owns the reasoning.
    ///
    /// NOTHING reads it yet: minted a slice ahead of its readers so that "the
    /// rows are the size walk's own answers" and "the queries read the rows"
    /// are two separately-witnessed claims, not one unreviewable change.
    #[expect(
        dead_code,
        reason = "minted a slice ahead of its readers so the rows are pinned before any query moves onto them; `expect` and not `allow`, so the suppression itself fails the build the moment the first reader lands"
    )]
    pub(crate) sizes: ck_types::ProjectSizeTable,
    /// The checker-visible TYPE seats of the §2a-generated routing text
    /// (`ck_types::SeatTypes`, settled by `seat_resolve`): span-keyed
    /// expressions the body checker records at their seated type — "the
    /// record IS its base word". Empty on the single-file path and for every
    /// actor-free closure.
    pub(crate) type_seats: ck_types::SeatTypes,
    /// The CONST seats resolved to their numbers (span → value, settled by
    /// `seat_resolve`): merged into each body's `ck_lower::SeatFacts` so a
    /// generated `0::usize` placeholder lowers to the number the driver
    /// settled — a message record's ABI byte width for the routing text's
    /// block sizing, and a provider instance's roster position for the
    /// forwarders (owner ruling #38).
    pub(crate) seat_consts: HashMap<Span, u32>,
    /// The PLACEMENT seats resolved to their fields (span → the declared
    /// instance's `(offset, plex bytes)`, settled by `placement`): merged into
    /// each body's `ck_lower::SeatFacts` so the boot's generated `0::usize`
    /// placeholder lowers to the address of that instance's field in the
    /// program plex (owner ruling #43).
    pub(crate) plex_seats: HashMap<Span, ck_lower::PlexField>,
    /// The program plex the placement folded — one row per placed instance,
    /// the footprint report's input (`sizes::program`). Empty for every
    /// program that declares no registered instance.
    pub(crate) plex: placement::ProgramPlex,
    /// The `fn`s whose bodies need their caller's bound
    /// (`docs/05-control.md` ruling 3), each with its bound-free parameter
    /// positions: LC6 stamps one copy of each per distinct argument type.
    /// Settled by `super::bound_templates`; empty on the single-file path.
    pub(crate) bound_templates: super::bound_templates::BoundTemplates,
    /// The impl methods with binders, each with which of them its template
    /// mentions: LC6 stamps one copy per call's value of those. Settled by
    /// `super::impl_templates`; empty on the single-file path.
    pub(crate) impl_templates: super::impl_templates::ImplTemplates,
}
