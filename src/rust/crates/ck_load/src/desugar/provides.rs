//! What the §2a desugar (`super`) recorded about an `actor Name provides
//! Effect { … }` head — the **actor provider** binding.
//!
//! Split from `desugar.rs` for the R3 file-LoC cap, the same reason
//! [`super::expansions`] is, and for the same structural reason: the type
//! belongs beside the pass that fills it, because only that pass can know the
//! answer. By the time anything downstream looks, the `actor` keyword is gone —
//! the block has been rewritten to a record plus trait impls — so the clause
//! survives here or nowhere.

/// One `actor Name provides Effect { … }` binding, recorded by the §2a desugar.
///
/// The ACTOR provider form exists because a provider that needs its own state
/// cannot be a module — a module-level `let mut` is not a declaration form at
/// all, and an actor's `let mut` bindings ARE its state (`docs/effects.md` ·
/// "Module providers vs actor providers"). Both forms bind the same way: the
/// provider is the MODULE, and its operations are the module-scope `fn`s the
/// page ends up with. That is why this row carries no fn list — the
/// provider-table pass reads the ops out of the linked scope for both forms,
/// through one code path.
///
/// **What an actor supplies, and how.** The receiver analysis
/// (`TouchCx::takes_c`) splits an actor's helpers in two: one that reaches no
/// actor state is emitted as a plain module-level `fn` and IS a module-scope
/// op, found by name like any provider fn; one that reaches state becomes a
/// `<Name>Ops` trait method with a trailing `c: <Name>` and is not — it is
/// reached through a generated FORWARDER instead (`super::forward`), and
/// [`receiver_ops`](Self::receiver_ops) is the row that says which forwarder
/// serves which operation.
#[derive(Debug, Clone)]
pub struct ActorProvides {
    /// The actor's own name — the desugared record's name.
    pub actor: String,
    /// The provided effect's name, as written in the clause.
    pub effect: String,
    /// Whether this actor declares a `receive` set, and therefore REGISTERS
    /// when it starts.
    ///
    /// The provider-instance lookup needs it and only this pass knows it: a
    /// receive-less actor started below a supervisor is TRANSIENT — never
    /// registered, region freed at `spawn`'s end — so it consumes no roster id
    /// (`crate::program::Roster::instance_ids`) and holds no state to provide
    /// from (`InstanceBinding::Transient` → E0505).
    pub registered: bool,
    /// The generated `record <actor>` name token's byte range in the
    /// DESUGARED source — the anchor a provider-table diagnostic reports at.
    ///
    /// Deliberately NOT the written clause's own span. A `Diagnostic` carries
    /// no "which text" tag (`ck_driver::load::render_file_split` partitions on
    /// the CODE, via `ck_load::is_desugar_native`), so a span is only
    /// renderable in the coordinate system its code is registered for. The
    /// provider table's codes are shared with the `mod … provides E` form and
    /// are desugared-coordinate; anchoring here keeps ONE coordinate system
    /// for one code, and the generated record IS the provider being reported
    /// on. Re-anchoring to the author's own clause means giving the actor form
    /// its own desugar-native code — worth doing when the unsupplied-operation
    /// diagnostic lands, not before.
    pub record_span: (usize, usize),
    /// Each state-reaching handler and the forwarder that serves it — the rows
    /// the provider table registers so `E::op(…)` binds to `ck_op_<op>`
    /// (`super::forward`).
    ///
    /// A handler with no row here got no forwarder (its parameter list could
    /// not be read by name), and keeps the honest **E0507** it has today.
    pub receiver_ops: Vec<ReceiverOp>,
    /// Every `0::usize` instance-id placeholder the forwarders wrote — byte
    /// ranges into the DESUGARED source, all taking this actor's ONE roster
    /// position (owner ruling #38), which the driver settles as a const seat.
    pub instance_seats: Vec<(usize, usize)>,
    /// Every forwarder's `base` PLACEMENT placeholder — byte ranges into the
    /// DESUGARED source, all taking this actor's ONE declared instance's field
    /// address in the program plex (owner ruling #43).
    pub placement_seats: Vec<(usize, usize)>,
    /// Every forwarder's SUPERVISOR-cell PLACEMENT placeholder — byte ranges
    /// into the DESUGARED source, all taking the ROOT's field address (owner
    /// ruling #47: the Supervisor is an actor, so the boot places it like every
    /// declared instance and the liveness probe's cell is a constant too).
    ///
    /// Un-settled there is nothing safe to read — a cell nobody passed cannot
    /// be recovered — so a call whose placement does not reach is refused
    /// (**E0508**) rather than fallen back on. That refusal carries what the
    /// pre-placement `ck_sup(host)` fallback used to.
    pub sup_seats: Vec<(usize, usize)>,
}

/// The three placeholder lists one provider actor's forwarders write, grouped:
/// the instance-id const seats (owner ruling #38), the instance address
/// PLACEMENT seats (#43) and the root Supervisor's cell PLACEMENT seats (#47).
/// They are one value because they are written together, one of each per
/// forwarder, and settled against the same fold.
#[derive(Debug, Default)]
pub(super) struct ForwarderSeats {
    /// The `0::usize` instance-id placeholders.
    pub(super) instance: Vec<(usize, usize)>,
    /// The `base` address placeholders.
    pub(super) placement: Vec<(usize, usize)>,
    /// The `must_base` cell placeholders — the root Supervisor's field.
    pub(super) sup: Vec<(usize, usize)>,
}

/// One provided operation reached through a generated forwarder: the operation
/// name the effect declares, and the module-scope `fn` that services it.
#[derive(Debug, Clone)]
pub struct ReceiverOp {
    /// The operation's name, as the effect declares it (`bump`).
    pub op: String,
    /// The generated forwarder's name (`ck_op_bump`).
    pub forwarder: String,
}

/// Record one `actor Name provides Effect` head's binding.
///
/// Both halves are captured at the one place that knows them: WHICH handlers
/// reach state (the receiver analysis) and WHAT now serves each of them (the
/// forwarder emission), so the provider table binds an operation instead of
/// merely reporting that it could not.
pub(super) fn row(
    actor: &str,
    effect: String,
    record_span: (usize, usize),
    registered: bool,
    receiver_ops: Vec<ReceiverOp>,
    seats: ForwarderSeats,
) -> ActorProvides {
    ActorProvides {
        actor: actor.to_owned(),
        effect,
        registered,
        record_span,
        receiver_ops,
        instance_seats: seats.instance,
        placement_seats: seats.placement,
        sup_seats: seats.sup,
    }
}
