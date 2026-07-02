//! The runtime floor — order 1 of the floor-first cascade
//! (`docs/impl/runtime/substrate-and-supervisor.md`).
//!
//! Everything that runs in CkLang is an actor; this crate is the smallest
//! substrate that can host one. It boots a root supervisor on a single carrier,
//! spawns a child actor into its own (safe) arena, runs the child's behavior to
//! completion, and reclaims the arena when it stops — emitting the lifecycle to
//! an in-memory [`MetaStream`] the test harness asserts on.
//!
//! Deliberately minimal: one thread, a shared event loop, run-to-completion, and
//! a safe arena stand-in (`unsafe_code` stays forbidden — decision 4 in
//! `docs/impl/runtime/README.md`). Concurrency between user actors, supervision
//! restart, and behavior evaluation over the lowered HIR are later orders.

mod arena;
mod assert;
mod emit;
mod entry;
pub mod wire;

pub use emit::{BOOT_HOLD_ENV, META_STREAM_ENV, emit_meta_event};

use std::collections::BTreeSet;

use ck_span::Span;

/// Stable identity for a running actor. The order-1 mirror of `ActorId<_>`
/// (`docs/actors.md`); the root supervisor is always [`ActorId`]`(0)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActorId(pub u32);

/// Why an actor left the system. Mirrors `DespawnReason`
/// (`docs/meta-substrate.md`). Order 1 only ever produces [`DespawnReason::Normal`]
/// (clean run-to-completion); the crash / kill / exit reasons are produced by the
/// failure-path and supervision orders.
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
    /// abandons the handler (`docs/assert.md`). The transport is the Panic
    /// transport; the signature stays clean (ambient + signature-invisible).
    Guard,
}

/// One observation on the meta substrate.
///
/// This is the **order-1 + order-2 subset** of the closed `MetaEvent` sum type
/// defined in `docs/meta-substrate.md`. The common envelope every event
/// eventually carries (`trace_id` / `wallclock` / `mode`) is deferred until a
/// later order needs it; keeping it off now also keeps the recorded stream
/// deterministic for assertions. `site` is carried per-variant where the
/// projection invariant requires it (every assert observation must point back
/// at real source — `docs/impl/runtime/README.md`).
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
    /// on **both** outcomes per `docs/assert.md`. The `operands` /
    /// `narrowed` fields of the canonical spec are deferred (a per-comparator
    /// payload shape and the guard-narrowing recognizer both depend on TY3/TY4
    /// — see `docs/meta-substrate.md`'s OPEN note); v0 carries the predicate
    /// text and hint, which is what the AI's verify-and-adapt loop reads first.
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
    /// fields the harness needs to render the test failure report; richer
    /// `operands`/`narrowed` fields land with the assert-data widening.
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
    /// signal"). Emitted at despawn from a real measured high-water
    /// (`arena::high_water`), never a hardcoded value. Part of slice M-start (the
    /// single-actor arena substrate); `MessageAllocated`-style per-message churn
    /// events land with messaging (R8).
    ArenaHighWater {
        /// The actor whose arena is reported.
        actor: ActorId,
        /// The peak bytes the arena bump-allocated over its life.
        bytes: u64,
    },
    /// An actor's arena was **reclaimed wholesale** on despawn — one drop of the
    /// whole region, no per-object free (`docs/impl/memory-model/arenas.md` ·
    /// "whole-arena reclaim on actor death"). Its presence for a spawned actor is
    /// the no-leak-across-a-spawn/death-cycle invariant (M1). Emitted after
    /// `ActorDespawned`, once the arena is actually freed.
    ArenaReclaimed {
        /// The actor whose arena was reclaimed.
        actor: ActorId,
    },
    /// An actor **crashed on an unhandled raise** (LC10;
    /// `decisions-error-and-type-model.md` §0): a `Panic::raise` propagated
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
/// supervisor and runs exactly one `Ephemeral` child to completion — the
/// single-actor shape order-5a compiles (`substrate-and-supervisor.md`). The
/// root is the universal [`ActorId`]`(0)` (`kind = "RootSupervisor"`, no
/// parent); the child is the first allocated id ([`ActorId`]`(1)`, `kind = name`,
/// parented to the root); the child then leaves with
/// [`DespawnReason::Normal`].
///
/// This is the **single source of truth** for the lifecycle's order, identities,
/// and kinds. The in-memory [`Runtime`] (the host-side model `ck_cktest` and
/// `app::run_actor` drive) reproduces this exact sequence through its own
/// [`MetaStream`]; the compiled floor entry (`entry::ck_rt_run_actor`) emits the
/// same sequence through the F4 file wire ([`emit_meta_event`]). A unit test
/// asserts the two agree, so the two emit sinks can never drift.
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

/// The in-memory recording of the meta substrate that the test harness inspects.
/// A later order serializes it at the substrate boundary; v1 keeps it transient.
#[derive(Debug, Default)]
pub struct MetaStream {
    events: Vec<MetaEvent>,
}

impl MetaStream {
    fn emit(&mut self, event: MetaEvent) {
        self.events.push(event);
    }

    /// Every event recorded so far, in emission order.
    #[must_use]
    pub fn events(&self) -> &[MetaEvent] {
        &self.events
    }
}

/// An actor's arena — a **safe bootstrap stand-in** for the real page-map region
/// (`docs/runtime.md#the-irreducible-intrinsics`). Whole-arena free on actor stop
/// is modeled as a Rust `drop`; `unsafe_code` stays forbidden until the
/// self-hosted floor genuinely needs raw regions (decision 4).
#[derive(Debug)]
struct Arena {
    high_water: usize,
}

impl Arena {
    fn new() -> Self {
        // Order 1 allocates nothing in a behavior, so the footprint is zero; the
        // field is the seed for real allocation accounting in a later order.
        Self { high_water: 0 }
    }
}

/// The runtime's inspectable state — the `RuntimeState` post-interpret artifact
/// (`docs/impl/runtime/README.md`). Order-1 subset: the set of live actors plus an
/// arena high-water mark, enough for the harness to observe that an actor's arena
/// was reclaimed on stop (no leak) without an `ArenaReclaimed` meta event — that
/// event is proposed and co-lands with the memory-model M7 slice.
#[derive(Debug, Default)]
pub struct RuntimeState {
    live: BTreeSet<u32>,
    arena_high_water: usize,
}

impl RuntimeState {
    /// How many actors are currently live (the root supervisor counts).
    #[must_use]
    pub fn live_count(&self) -> usize {
        self.live.len()
    }

    /// Whether `actor` is currently live.
    #[must_use]
    pub fn is_live(&self, actor: ActorId) -> bool {
        self.live.contains(&actor.0)
    }

    /// The largest total arena footprint seen so far (leak detection).
    #[must_use]
    pub fn arena_high_water(&self) -> usize {
        self.arena_high_water
    }
}

/// The handle a running behavior uses to talk to the floor. Order 1 exposed the
/// actor's identity; order 2 adds the meta-substrate emission seam — the
/// behavior pushes [`MetaEvent`]s through here, and the floor records them on
/// the [`MetaStream`].
#[derive(Debug)]
pub struct ActorCtx<'a> {
    actor: ActorId,
    meta: &'a mut MetaStream,
}

impl ActorCtx<'_> {
    /// The identity of the actor this behavior is running as.
    #[must_use]
    pub fn actor_id(&self) -> ActorId {
        self.actor
    }

    /// Record one observation on the actor's meta substrate. The behavior layer
    /// (the codegen path: lowering → Cranelift → run) will call this for
    /// `AssertEvaluated` / `TestStarted` / `TestPassed` / `TestFailed` — the
    /// event set defined in `docs/meta-substrate.md`. Lifecycle events
    /// (`ActorSpawned` / `ActorDespawned`) are emitted by the floor itself, not
    /// by behaviors, so nothing routes them through here.
    pub fn emit(&mut self, event: MetaEvent) {
        self.meta.emit(event);
    }
}

/// What an actor does when it runs. Order 1 runs it to completion as a Rust
/// closure; once the codegen path (lowering → Cranelift → run) lands, the
/// closure is the compiled actor body, which emits its observations through the
/// [`ActorCtx`].
pub type Behavior = Box<dyn for<'a> FnOnce(&mut ActorCtx<'a>)>;

/// The runtime floor: the root supervisor, the single-carrier event loop, the
/// `MetaStream`, and the `RuntimeState`. Boot it, then spawn actors under the
/// root.
#[derive(Debug)]
pub struct Runtime {
    root: ActorId,
    next_id: u32,
    meta: MetaStream,
    state: RuntimeState,
}

impl Runtime {
    /// Boot the substrate: bring up the universal root supervisor that every
    /// actor — including `Main` — lives under. Emits the root's `ActorSpawned`.
    #[must_use]
    pub fn boot() -> Self {
        let root = ActorId(0);
        let mut runtime = Self {
            root,
            next_id: 1,
            meta: MetaStream::default(),
            state: RuntimeState::default(),
        };
        runtime.state.live.insert(root.0);
        runtime.meta.emit(MetaEvent::ActorSpawned {
            actor: root,
            kind: "RootSupervisor".to_owned(),
            parent: None,
        });
        runtime
    }

    /// The universal root supervisor.
    #[must_use]
    pub fn root(&self) -> ActorId {
        self.root
    }

    /// The recorded meta substrate.
    #[must_use]
    pub fn meta(&self) -> &MetaStream {
        &self.meta
    }

    /// The inspectable runtime state.
    #[must_use]
    pub fn state(&self) -> &RuntimeState {
        &self.state
    }

    /// Spawn an `Ephemeral` child under the root, run its behavior to completion
    /// on the single carrier, then stop it and reclaim its arena. Returns the new
    /// actor's id.
    ///
    /// This is the order-1 spawn **mechanism** — the user-facing `Type::spawn()`
    /// return shape is a deferred design question (`todo #1`).
    pub fn spawn(&mut self, kind: &str, behavior: Behavior) -> ActorId {
        let actor = self.allocate_actor();
        let arena = Arena::new();

        self.state.live.insert(actor.0);
        self.state.arena_high_water = self.state.arena_high_water.max(arena.high_water);
        self.meta.emit(MetaEvent::ActorSpawned {
            actor,
            kind: kind.to_owned(),
            parent: Some(self.root),
        });

        // Single carrier, run-to-completion: the behavior runs here, start to end.
        // The arena lives for exactly this span.
        let mut ctx = ActorCtx {
            actor,
            meta: &mut self.meta,
        };
        behavior(&mut ctx);

        // Stop: the arena is reclaimed and the actor leaves the live set. The safe
        // stand-in holds no real region yet, so reclaim is observable as the
        // live-set removal (and `arena` dropping at scope end); a later order frees
        // a real arena here — whole-arena free in one shot, no GC.
        self.state.live.remove(&actor.0);
        self.meta.emit(MetaEvent::ActorDespawned {
            actor,
            reason: DespawnReason::Normal,
        });

        actor
    }

    fn allocate_actor(&mut self) -> ActorId {
        let id = ActorId(self.next_id);
        self.next_id = self
            .next_id
            .checked_add(1)
            .expect("actor id space exhausted");
        id
    }
}

#[cfg(test)]
mod tests {
    use super::{ActorId, DespawnReason, MetaEvent, Runtime};

    #[test]
    fn boot_brings_up_the_root_supervisor() {
        let runtime = Runtime::boot();

        assert_eq!(runtime.root(), ActorId(0));
        assert_eq!(runtime.state().live_count(), 1);
        assert!(runtime.state().is_live(runtime.root()));
        assert_eq!(
            runtime.meta().events().to_vec(),
            vec![MetaEvent::ActorSpawned {
                actor: ActorId(0),
                kind: "RootSupervisor".to_owned(),
                parent: None,
            }]
        );
    }

    #[test]
    fn spawn_runs_to_completion_and_reclaims_the_arena() {
        let mut runtime = Runtime::boot();
        let root = runtime.root();

        let child = runtime.spawn("Noop", Box::new(|_ctx| {}));

        // The lifecycle is observable end to end on the stream.
        assert_eq!(
            runtime.meta().events().to_vec(),
            vec![
                MetaEvent::ActorSpawned {
                    actor: root,
                    kind: "RootSupervisor".to_owned(),
                    parent: None,
                },
                MetaEvent::ActorSpawned {
                    actor: child,
                    kind: "Noop".to_owned(),
                    parent: Some(root),
                },
                MetaEvent::ActorDespawned {
                    actor: child,
                    reason: DespawnReason::Normal,
                },
            ]
        );

        // Reclaim: the child is no longer live; only the root remains.
        assert!(!runtime.state().is_live(child));
        assert_eq!(runtime.state().live_count(), 1);
    }

    #[test]
    fn the_behavior_runs_as_the_spawned_actor() {
        use std::cell::RefCell;
        use std::rc::Rc;

        let mut runtime = Runtime::boot();

        // The behavior records the identity it sees; proving it (a) actually ran
        // and (b) ran as the freshly spawned actor, not the root.
        let seen: Rc<RefCell<Option<ActorId>>> = Rc::new(RefCell::new(None));
        let seen_in_behavior = Rc::clone(&seen);
        let child = runtime.spawn(
            "Identify",
            Box::new(move |ctx| {
                *seen_in_behavior.borrow_mut() = Some(ctx.actor_id());
            }),
        );

        assert_eq!(*seen.borrow(), Some(child));
        assert_ne!(child, runtime.root());
    }

    #[test]
    fn single_actor_lifecycle_matches_the_in_memory_runtime() {
        // The factored sequence the compiled file-wire entry emits must be the
        // exact sequence the in-memory `Runtime` records for boot + one spawn —
        // same order, ids, kinds, despawn reason — so the two emit sinks (file
        // wire vs in-memory `MetaStream`) can never drift.
        let mut runtime = Runtime::boot();
        runtime.spawn("Main", Box::new(|_ctx| {}));

        assert_eq!(
            runtime.meta().events().to_vec(),
            super::single_actor_lifecycle("Main").to_vec(),
        );
    }

    #[test]
    fn second_spawn_gets_a_fresh_id_and_does_not_leak() {
        let mut runtime = Runtime::boot();
        let first = runtime.spawn("Noop", Box::new(|_ctx| {}));
        let second = runtime.spawn("Noop", Box::new(|_ctx| {}));

        assert_ne!(first, second);
        // Both children reclaimed; only the root supervisor stays live.
        assert_eq!(runtime.state().live_count(), 1);
        assert_eq!(runtime.state().arena_high_water(), 0);
    }
}
