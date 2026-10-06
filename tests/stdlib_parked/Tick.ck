// Tick.ck — the recurring tick's CkLang surface. Two verbs, one word: STOP
// writes 0 through the handle, ARM writes 1 back.
//
// `Floor::tick(handler, cell, id, interval)` is the one sanctioned non-1:1
// grain (`plan_intrinsics.md` §2a). It registers and returns; the receipt it
// hands back is a `TickHandle`, and the tick LIFECYCLE law (owner, 2026-07-03)
// says a registration is torn down in a `defer` — on BOTH exits, normal and
// crash, so no tick outlives its owner:
//
//   let h = Floor::tick(beat, cell, 7, 30000000);
//   defer Tick::stop(h);
//
// A `defer` is how a FUNCTION that owns a registration for the length of its
// own body releases it. An ACTOR's registration outlives the call that made it
// — the whole point is that it fires after `ck_start` returns — so an actor
// stores its handle in `state` and releases it in `despawn` (`plan_actor.md`
// §1b). Same law, different scope holder: no tick outlives its owner.
//
// **Why this is CkLang and not a second floor grain.** The grain count is
// locked at one (`SANCTIONED_OPCODES` holds exactly `tick`), so `stop` may not
// be an opcode. It does not need to be. The `TickHandle` IS the machine address
// of the registration's `active` word, so stopping a tick is one ordinary
// `Floor::store` through the memory leaves the floor already has — the same
// `load`/`store`/`address_at` trio every other unit reaches memory with. The
// handle's `.value` is its `usize` word (the wrapper-newtype rep read) and
// `Address(..)` names that word as the one absolute address, exactly as
// `Alloc::address` does.
//
// A stopped row stays allocated — the table over-writes, it never frees
// (`Clock.ck`'s law, and the receive-block law in `CLAUDE.md`). Stopping twice
// is harmless: the second store writes the zero that is already there.
//
// **`arm` is `stop` with the other constant.** Because the row survives its own
// stop, the handle keeps naming it, and writing 1 back makes it live again from
// the `next_due` the drive last anchored — the recurrence re-anchors a row when
// it FIRES it, so a handler that stops itself on entry and arms itself on exit
// paces exactly as it did before. That pair is the per-actor drive's reentrancy
// guard (`ck_load::desugar::drive`): the registration is inactive for the
// whole of its own handler, so the one recurrence cannot select the row again
// while the previous call is still on the stack. It is a guard by CONSTRUCTION
// — the scheduler has nothing to pick — not a flag something must remember to
// read.

mod Tick

fn stop(h: TickHandle) -> Unit = Floor::store::<Int>(Address(h.value), 0)

fn arm(h: TickHandle) -> Unit = Floor::store::<Int>(Address(h.value), 1)
