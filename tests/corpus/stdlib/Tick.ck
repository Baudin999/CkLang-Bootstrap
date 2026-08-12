// Tick.ck — the recurring tick's CkLang surface. Today that is exactly one
// verb: STOP.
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

mod Tick

fn stop(h: TickHandle) -> Unit = Floor::store::<Int>(Address(h.value), 0)
