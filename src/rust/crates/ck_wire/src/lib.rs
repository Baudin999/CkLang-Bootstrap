#![forbid(unsafe_code)]

//! The meta-stream **event model + wire codec** — the HOST side of the
//! two-substrate runtime's observability seam.
//!
//! Since FS8 everything that *emits* meta events is lowered CkLang
//! (`stdlib/Meta.ck` frames the records inside the running program); Rust's
//! only remaining involvement is *reading* the stream back — compiler/host
//! tooling, squarely inside plan.md §1's "Rust compiles" scope (compiling
//! includes reading observability). This crate holds the closed [`MetaEvent`]
//! sum type and the length-prefixed record codec ([`wire`]) the host reader
//! ([`read_record`](wire::read_record)) decodes with.
//!
//! The write half of the codec ([`wire::frame`] / [`wire::serialize`]) is kept
//! deliberately: it is the executable specification the round-trip unit tests
//! pin the byte layout with, and the checked-in libc golden streams
//! (`ck_driver/tests/goldens/*.meta`) stay decodable against it forever. No
//! production Rust path emits events anymore — `Meta.ck` is the sole emitter.
//!
//! History: this model + codec lived in the deleted `ck_rt` runtime crate
//! (one source of truth between the Rust floor writer and the host reader).
//! The writer is CkLang now; the source of truth is unchanged — `Meta.ck`'s
//! word-store framing is bit-compatible with [`wire`], gated by the golden
//! diffs in `ck_driver/tests/`.

pub mod wire;

use ck_span::Span;

/// Stable identity for a running actor. The host-side mirror of `ActorId<_>`
/// (`docs/actors.md`); the root supervisor is always [`ActorId`]`(0)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActorId(pub u32);

/// Why an actor left the system. Mirrors `DespawnReason`
/// (`docs/meta-substrate.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DespawnReason {
    /// The behavior ran to completion without raising.
    Normal,
    /// The actor was asked to stop.
    Stopped,
    /// The behavior raised; the payload travels on the error path.
    Crashed,
    /// A supervisor killed the actor.
    SupervisorKilled,
    /// The whole program is exiting.
    ProgramExit,
}

/// Which shape an `Assert::*` operation is — soft (non-fatal, collect-all) or
/// `guard` (fatal, raises). Mirrors `data AssertKind { Soft, Guard }` from
/// `docs/meta-substrate.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssertKind {
    /// `Assert::check` / `Assert::equal` / … — non-fatal observation. Continues.
    Soft,
    /// `Assert::guard` — fatal: on failure, raises `AssertViolation` and
    /// abandons the handler (`docs/assert.md`).
    Guard,
}

/// One observation on the meta substrate.
///
/// This is the host-decoded subset of the closed `MetaEvent` sum type defined
/// in `docs/meta-substrate.md`. The common envelope every event eventually
/// carries (`trace_id` / `mode`) is deferred until a later order needs it;
/// the emit timestamp already rides the wire envelope
/// ([`wire::Record::timestamp_nanos`]). `site` is carried per-variant where
/// the projection invariant requires it (every assert observation must point
/// back at real source — `docs/impl/runtime/README.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetaEvent {
    /// An actor entered the system.
    ActorSpawned {
        /// The new actor.
        actor: ActorId,
        /// The actor type's name (e.g. the declared `actor` name).
        kind: String,
        /// The spawning parent, or `None` for the universal root supervisor.
        parent: Option<ActorId>,
    },
    /// An actor left the system; its arena is reclaimed.
    ActorDespawned {
        /// The departing actor.
        actor: ActorId,
        /// Why it left.
        reason: DespawnReason,
    },
    /// A message was handed to an actor's mailbox.
    MessageSent {
        /// The sending actor.
        from: ActorId,
        /// The receiving actor.
        to: ActorId,
        /// The message type's name.
        type_name: String,
    },
    /// An actor took a message off its mailbox.
    MessageReceived {
        /// The receiving actor.
        by: ActorId,
        /// The message type's name.
        type_name: String,
    },
    /// One assert observation — soft or `guard`, pass or fail. Both shapes emit
    /// on **both** outcomes per `docs/assert.md`. The `operands` / `narrowed`
    /// fields of the canonical spec are deferred (see `docs/meta-substrate.md`'s
    /// OPEN note); v0 carries the predicate text and hint, which is what the
    /// AI's verify-and-adapt loop reads first.
    AssertEvaluated {
        /// The actor whose behavior was evaluating the assert.
        actor: ActorId,
        /// Soft (`check` / `equal` / …) vs `guard`.
        kind: AssertKind,
        /// Verbatim predicate source text — the AI reads it side-by-side with
        /// `site` to locate the failing line.
        predicate: String,
        /// Whether the predicate held.
        passed: bool,
        /// Optional human-written explanation (the second arg to `Assert::*`).
        hint: Option<String>,
        /// Source location of the assert call site.
        site: Span,
    },
    /// A `test fn` or actor `test` body started running.
    TestStarted {
        /// The actor whose behavior is the test.
        actor: ActorId,
        /// The displayable test name.
        test_name: String,
    },
    /// A `test fn` or actor `test` body finished with no failed asserts and no
    /// guard violation.
    TestPassed {
        /// The actor whose test passed.
        actor: ActorId,
        /// The displayable test name.
        test_name: String,
    },
    /// A `test fn` or actor `test` body finished with one or more failed soft
    /// asserts *and/or* a fatal `Assert::guard` raise. The `failed` list mirrors
    /// the canonical `failed_asserts: List<AssertEvaluated>` — v0 carries the
    /// fields the harness needs to render the test failure report.
    TestFailed {
        /// The actor whose test failed.
        actor: ActorId,
        /// The displayable test name.
        test_name: String,
        /// One entry per failed assert (soft *and* the fatal guard if any).
        failed: Vec<FailedAssert>,
    },
    /// The **peak byte footprint** an actor's arena reached over its lifetime —
    /// the leak / memory-pressure signal on the meta substrate
    /// (`docs/impl/memory-model/arenas.md` · "high-water marks are the leak
    /// signal"). Emitted at despawn from a real measured high-water, never a
    /// hardcoded value.
    ArenaHighWater {
        /// The actor whose arena is reported.
        actor: ActorId,
        /// The peak bytes the arena bump-allocated over its life.
        bytes: u64,
    },
    /// An actor's arena was **reclaimed wholesale** on despawn — one drop of the
    /// whole region, no per-object free (`docs/impl/memory-model/arenas.md` ·
    /// "whole-arena reclaim on actor death"). Emitted after `ActorDespawned`,
    /// once the arena is actually freed.
    ArenaReclaimed {
        /// The actor whose arena was reclaimed.
        actor: ActorId,
    },
    /// An actor **crashed on an unhandled raise** (LC10;
    /// `docs/decisions/decisions-error-and-type-model.md` §0): a `Panic::raise` propagated
    /// past every `trap` to the actor boundary. A crash is a VALID outcome —
    /// *provided* the supervisor observes it and this event records **why**:
    /// the raised payload's type, the mandatory hint, and the raise site. It
    /// is emitted just before the actor's `ActorDespawned { Crashed }`. For a
    /// bare `fn main` program the "actor" is the root [`ActorId`]`(0)`.
    ActorCrashed {
        /// The actor that crashed.
        actor: ActorId,
        /// The raised payload's type name (e.g. `BoomErr::Oops`).
        error: String,
        /// The raise's mandatory hint.
        hint: String,
        /// The raise site's source span.
        site: Span,
    },
}

/// One failed-assert record carried inside [`MetaEvent::TestFailed`]. Holds the
/// same key fields as [`MetaEvent::AssertEvaluated`] (kind / predicate / hint /
/// site) — but never `passed`, since by construction these are all `false` —
/// so the test report can render every failure in one summary without scanning
/// the stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedAssert {
    /// Soft (`check` / `equal` / …) vs `guard`.
    pub kind: AssertKind,
    /// Verbatim predicate source text.
    pub predicate: String,
    /// Optional human-written explanation.
    pub hint: Option<String>,
    /// Source location of the assert call site.
    pub site: Span,
}

/// The canonical lifecycle event sequence for a program that boots the root
/// supervisor and runs exactly one child to completion — the single-actor
/// shape the supervisor floor compiles (`substrate-and-supervisor.md`). The
/// root is the universal [`ActorId`]`(0)` (`kind = "RootSupervisor"`, no
/// parent); the child is the first allocated id ([`ActorId`]`(1)`, `kind =
/// name`, parented to the root); the child then leaves with
/// [`DespawnReason::Normal`].
///
/// This is the **single source of truth** for the lifecycle's order,
/// identities, and kinds; the gate fixtures assert compiled streams against
/// it. (The freestanding `Supervisor.ck` ships the `kind` strings empty — a
/// declared residue the gates normalize before comparing.)
#[must_use]
pub fn single_actor_lifecycle(name: &str) -> [MetaEvent; 3] {
    let root = ActorId(0);
    let child = ActorId(1);
    [
        MetaEvent::ActorSpawned {
            actor: root,
            kind: "RootSupervisor".to_owned(),
            parent: None,
        },
        MetaEvent::ActorSpawned {
            actor: child,
            kind: name.to_owned(),
            parent: Some(root),
        },
        MetaEvent::ActorDespawned {
            actor: child,
            reason: DespawnReason::Normal,
        },
    ]
}
