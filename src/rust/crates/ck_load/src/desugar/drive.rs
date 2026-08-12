//! The **per-actor drive** (owner decision D4) — the generated CkLang that
//! makes an actor service its own mailboxes.
//!
//! Every actor with a receive set registers **one** `Floor::tick` in its own
//! generated `ck_start` and drains **its own** mailboxes when that tick fires.
//! Nobody else's business: there is no scan of anybody's spawn body, no root
//! privilege, and no central loop. A grandchild — an actor started inside a
//! `receive`, or inside a helper, or ten levels down — is identical to a child,
//! because the only thing that makes an actor run is a row it registered for
//! itself.
//!
//! That replaces the receive-less root's registry pump, which was page-local:
//! it drained the targets it could read out of one `spawn` function's TEXT, so
//! anything started anywhere else was registered, addressable, and never
//! dispatched.
//!
//! # The shape, in the order it runs
//!
//! ```text
//! ck_start:  mmap → seat the record → install mailboxes → register → spawn
//!            → ck_arm      (the tick is registered LAST — see below)
//! <the one recurrence in the entry shell parks, then fires the row>
//! ck_beat:   the tick handler — `Fn(Region, Int) -> Int`, the leaf's signature
//! ck_serve:  is this instance still live? (a stopped actor's row is already
//!            disarmed, so this is a belt-and-braces read, never a dereference)
//! ck_turn:   DISARM → ck_drain → re-arm if the actor survived its own drain
//! ```
//!
//! # Why the registration is the LAST thing `ck_start` does
//!
//! An actor is addressable before it is initialised (`67760b30` moved the mint
//! and the registry write ahead of the user's `spawn`, to fix a use-after-free
//! when a `spawn` body stops the instance it is initialising). The tick must
//! not compose with that: a fire between the registration and the end of
//! `spawn` would dispatch a message into half-built state. `ck_arm` therefore
//! runs after `ActorSpawn::spawn(c)` returns, and it is guarded on the
//! instance still being live — a `spawn` body may lawfully stop its own actor,
//! and there is then nothing to drive.
//!
//! # The reentrancy guard: one-shot per drain, re-armed at the end
//!
//! `state` is `uniq`; two dispatches inside it at once would break the
//! soundness argument for `with mut`. So the handler makes its own
//! registration **one-shot for the span of its body**: `ck_turn` writes 0
//! through the handle on entry and writes it back on exit (`Tick::stop` /
//! `Tick::arm` — the same one word, no second opcode, no second state field).
//! The recurrence re-anchors a row to `now + interval` when it FIRES it, so the
//! pacing is unchanged by the round trip.
//!
//! This is a guard by CONSTRUCTION rather than by flag: while a handler runs,
//! its row is not a candidate the scheduler could pick, so there is nothing to
//! detect and nothing to remember to read. A busy word would have needed a
//! second header field and would have detected reentry *after* it happened;
//! this prevents the selection. It also composes with the hard kill for free —
//! a handler that stops its own actor leaves the row disarmed, which IS the
//! teardown, and the re-arm is skipped because the liveness probe says the
//! instance is gone.
//!
//! # Teardown lives in `despawn`, not in a `defer`
//!
//! `plan_actor.md` §1b is the law: the handle is stored in `state` and released
//! in `despawn`. `defer` cannot serve here — it is BLOCK-scoped and runs at the
//! enclosing block's normal exit (`ck_lower::lower::raise_lower`), so a `defer`
//! in `ck_start` would fire the moment `ActorSpawn::spawn(c)` returned and tear
//! the registration down before the actor had ever run.

use std::fmt::Write as _;

/// The per-actor tick interval when `project.ck` declares none, in nanoseconds
/// (owner ruling, 2026-08-12: the interval is a `project.ck` setting —
/// `const tickInterval: Int` — defaulting to 1 ms).
///
/// **Do not "optimise" this downwards.** It is not a round number picked for
/// looks; it is where measured timing error stops dominating. `nanosleep`
/// overshoots by a flat **~52 µs at every request size** on this machine
/// (`/proc/self/timerslack_ns` is 50000), so the error is ADDITIVE, not
/// proportional — requested → actual is off by 102% at 50 µs, 51% at 100 µs,
/// 20% at 250 µs, 10% at 500 µs, **5.8% at 1 ms**, 2.6% at 2 ms. The tick gates
/// assert wall clock as the parked-not-spun proxy, and below ~500 µs those
/// assertions start measuring timer slack rather than the tick, and go flaky.
///
/// The speed a lower value would buy is illusory anyway: a drain services every
/// message RESIDENT when it began, so a burst costs ONE period rather than one
/// per message. (A chain does cost a period per hop — a message a handler
/// enqueues waits for the next tick — which is what makes a tick's duration
/// `resident × worst handler` and therefore calculable; `lifecycle.rs`'s
/// `emit_drain_pass`.) A typical actor test is 1–2 periods (~2 ms) and a
/// root → child → grandchild chain is one period per hop (~3 ms); even if all
/// ~118 corpus apps were tick-driven at three periods each that is ~350 ms for
/// the entire suite. 1 ms is where timing error drops under 6% while the
/// corpus cost stays negligible.
pub const DEFAULT_TICK_INTERVAL_NS: u64 = 1_000_000;

/// The smallest interval `project.ck` may declare, in nanoseconds.
///
/// Below this a park is not a park. `nanosleep`'s flat ~52 µs overshoot means a
/// requested 50 µs actually delivers ~101 µs — half the asked-for rate — so an
/// interval under 100 µs is a spin in practice, dressed as a period. This is
/// the same discipline `Clock.ck` applies with `ClockMisuse::ZeroInterval` ("a
/// zero or negative period would spin — indefinite execution lives in the park,
/// never in a loop"), with the floor raised from "positive" to "actually
/// achievable on this kernel".
pub const MIN_TICK_INTERVAL_NS: u64 = 100_000;

/// The byte offset of the record's `tick` header field. The record layout law
/// (`plan_actor_state.md` §6) puts the three compiler-appended header words
/// first, in declaration order — `id` at 0, `sup` at 8, `tick` at 16 — and the
/// actor's own bindings after them. `Supervisor.ck` addresses its own state by
/// exactly this arithmetic, for exactly this reason: the region IS the record.
const TICK_FIELD_OFFSET: u64 = 16;

/// Emit the drive.
///
/// `ck_disarm` is emitted for EVERY actor, because the generated `Actor::stop`
/// is uniform and a receive-less actor's `tick` word is the zero its fresh
/// mapping came with — the guard is what makes "release the registration"
/// mean nothing for an actor that never armed one.
///
/// Everything else is emitted only when the actor has a receive set. An actor
/// with no `receive` has no mailbox at all (the size law is `Σ over receive
/// fns` — zero terms), so there is nothing for a tick to drain and no row is
/// registered. That is also why such an actor cannot hold the program open:
/// program exit is the last active row going away, and it never made one.
pub(super) fn emit_drive_fns(name: &str, registered: bool, tick_ns: u64, out: &mut String) {
    out.push_str(
        "// Release this actor's tick registration — the `despawn` half of the tick\n\
         // lifecycle law. Guarded on the handle being real: an actor that never armed\n\
         // one (no receive set, or a `spawn` body that stopped the instance before the\n\
         // registration) carries the zero its fresh mapping came with, and 0 is not an\n\
         // address to store through.\n\
         fn ck_disarm(h: TickHandle) -> Int {\n  \
         if h.value > 0::usize {\n    \
         Tick::stop(h);\n  \
         }\n  \
         0\n}\n\n",
    );
    if !registered {
        return;
    }
    let _ = write!(
        out,
        "// ck-generated per-actor drive (owner decision D4): this actor registers ONE\n\
         // `Floor::tick` and services its OWN mailboxes when it fires. No scan, no root\n\
         // privilege, no central loop — a grandchild is identical to a child.\n\
         fn ck_view(base: usize) -> Region {{\n  \
         Region {{ offset: base, size: sizeof::<{name}>() }}\n}}\n\n\
         // The `tick` header word, per the record layout law (§6: id, sup, tick, then\n\
         // the actor's own bindings).\n\
         fn ck_hoff() -> usize = {TICK_FIELD_OFFSET}::usize\n\n\
         fn ck_hnd(base: usize) -> TickHandle {{\n  \
         Floor::load::<TickHandle>(Floor::address_at(ck_view(base), ck_hoff()))\n}}\n\n\
         fn ck_seth(base: usize, h: TickHandle) -> Unit {{\n  \
         Floor::store::<TickHandle>(Floor::address_at(ck_view(base), ck_hoff()), h);\n}}\n\n"
    );
    out.push_str(
        "// The tick handler, at the leaf's declared signature `Fn(Region, Int) -> Int`.\n\
         // The `cell` capture carries the Supervisor's registry base in its offset word;\n\
         // the `id` capture is this instance's registry id. Both are ORDINARY VALUES the\n\
         // registration site handed over — the closure destructured into data, never a\n\
         // stored function pointer.\n\
         fn ck_beat(cell: Region, id: Int) -> Int {\n  \
         ck_serve(cell.offset, id::usize)\n}\n\n\
         fn ck_serve(cell: usize, id: ActorId) -> Int {\n  \
         let base = Supervisor::peek_base(cell, id);\n  \
         if base > 0 {\n    \
         ck_turn(base::usize, cell, id);\n  \
         }\n  \
         0\n}\n\n\
         // ONE pass: disarm, drain, re-arm. The registration is inactive for the whole\n\
         // of its own handler, so the recurrence cannot select this row again while the\n\
         // previous call is still on the stack — the reentrancy guard, by construction.\n\
         // The re-arm is skipped when the drain stopped this actor: a dead instance\n\
         // leaves its row disarmed, which is what lets the program end.\n\
         fn ck_turn(base: usize, cell: usize, id: ActorId) -> Int {\n  \
         let h = ck_hnd(base);\n  \
         Tick::stop(h);\n  \
         ck_drain(cell, id);\n  \
         let live = Supervisor::peek_base(cell, id);\n  \
         if live > 0 {\n    \
         Tick::arm(h);\n  \
         }\n  \
         0\n}\n\n",
    );
    let _ = write!(
        out,
        "// Arm this instance's drive — the LAST thing `ck_start` does, so no fire can\n\
         // land before `spawn` has returned. Guarded: a `spawn` body may lawfully stop\n\
         // the instance it is initialising, and a dead actor has nothing to drive.\n\
         fn ck_arm(cell: usize, id: ActorId) -> Int {{\n  \
         let base = Supervisor::peek_base(cell, id);\n  \
         if base > 0 {{\n    \
         ck_wind(base::usize, cell, id);\n  \
         }}\n  \
         0\n}}\n\n\
         fn ck_wind(base: usize, cell: usize, id: ActorId) -> Int {{\n  \
         let ckcell = Region {{ offset: cell, size: 8::usize }};\n  \
         let h = Floor::tick(ck_beat, ckcell, id::Int, {tick_ns});\n  \
         ck_seth(base, h);\n  \
         0\n}}\n\n"
    );
}
