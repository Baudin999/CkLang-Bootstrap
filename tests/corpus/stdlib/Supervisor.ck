// Supervisor — impl: the registry + router core of the actor runtime
// (plan_actor_state.md §3a/§4/§8 steps 2–3), in PURE CkLang over the
// registered floor ISA (`Floor::{load,store,address_at}` word ops — the
// Ring.ck / Arena.ck header-words precedent) plus a REAL LC10 `Panic::raise`
// on each misuse path. The OLD special forms (`dispatch`/`adopt`/`evict`/
// `raise_word`) and the run/teardown protocol they carried are DELETED with
// the routing slice — nothing here is an `= intrinsic`; the ratchet
// tightened (`plan_execution.md` §2).
//
// THE REGISTRY IS THE SUPERVISOR'S OWN STATE (plan §4): conceptually its
// actor-scope `let mut` — one live-instance table, living in the Supervisor's
// OWN region (owner ruling 2026-07-24: there is no program scope; there are
// only actors — no global cell). `start` acquires that region (the degenerate
// root case) and hands its base back; every caller then receives the base as
// an ordinary `cell: usize` parameter — the value the generated `ck_start`
// threads on as `sup` and every actor reaches thereafter as `c.sup` (its own
// compiler-appended field). Every fn below is plain word-level CkLang over
// that passed base — nothing ambient, nothing global.
//
// BOUNDED, ID-INDEXED, NO HASHING (plan §4): ids mint 1..=64 and never
// recycle (the mint counter only grows); a row holds the instance's region
// base, 0 = dead. `T` never appears here — the per-type send/drain fns are
// GENERATED per actor by the desugar (monomorphic CkLang in the actor's own
// module); this module owns only the type-blind id → base table. Register
// past the bound RAISES `Registry::Full` (bounded-everything); a send to a
// dead id RAISES `Registry::Gone` (errors at the core, never a silent drop).
//
// PROGRAM EXIT IS AN EMPTY REGISTRY (plan §3a): the root actor's generated
// pump loops `while Supervisor::live(cell) > 0`, so the registry emptying —
// the Supervisor reading its own state — ends the drain, `main` returns, and
// the entry epilogue exits the process. No quiescence detection, no mailbox
// scan.
//
// Registry table layout (zero-initialized by mmap, so no install step exists):
//   word 0 (offset  0): next-id mint counter (ids 1..; 0 = transient)
//   word 1 (offset  8): live count — the §3a exit probe
//   word 2 (offset 16): row for id 0 — permanently 0 (a receive-less,
//                       never-registered actor carries id 0; its deregister
//                       is a lawful no-op through this row)
//   word 2+i          : row for id i — the instance's region base, 0 = dead

mod Supervisor

trait Error { hint: String }

data Registry composes Error {
  Full,
  Gone
}

// The registry table's byte size, as ONE shared definition (plan §4): both
// `start` (the mmap that acquires the table) and `table` (the Region view over
// it) read it, so the layout lives in exactly one place — never two literals.
// A niladic fn (not a bare `const`) so it resolves in value position exactly
// like every other stdlib size expression. Two header words + the id-0 row +
// one row per bounded id (8 bytes each): 8 * (3 + 64) = 536.
fn registry_bytes() -> usize {
  536::usize
}

// Supervisor::start — the ROOT degenerate case (plan §4, owner R1 2026-07-24).
// The Supervisor's OWN "region" IS the registry table: acquire it (zero-filled
// by mmap — the mint counter, live count, and every row start 0, so no install
// step) and hand its base back. That base is the value the root
// `impl Actor<T>::start` captures and threads into `ck_start` as `sup`; every
// actor stores it in its own `sup` field and reaches it thereafter as `c.sup`.
// The Supervisor registers NOTHING and holds no id: nothing sends to it by id —
// callers invoke its fns with the base directly.
fn start() -> usize {
  Floor::mmap(registry_bytes())
}

// --- Meta events (the spawn protocol's observable halves) ------------------

// Emit the two spawn events: the root supervisor (actor 0, no parent), then the
// first child actor (actor 1, parented to the root). Single-actor ids, stated
// honestly — the multi-actor meta slice parameterizes them.
fn begin() -> Unit {
  Meta::spawned_root();
  Meta::spawned(1, 0);
}

// Emit the child's despawn + the two arena observations, in the libc floor's
// event order (despawn, then high water, then reclaim). The actor path
// allocates nothing in the shared arena, so the high water is honestly 0.
fn finish() -> Unit {
  Meta::despawned(1, 0);
  Meta::arena_high_water(1, 0);
  Meta::arena_reclaimed(1);
}

// --- The registry (id → instance base) --------------------------------------

// The registry table as a Region over the passed base — every load/store below
// goes through this one view, so the layout lives in exactly one place.
fn table(cell: usize) -> Region {
  Region { offset: cell, size: registry_bytes() }
}

// The live-instance count — the §3a program-exit probe the root pump reads
// (`while live(cell) > 0`): zero live instances = nothing can ever run again.
fn live(cell: usize) -> Int {
  Floor::load::<Int>(Floor::address_at(table(cell), 8::usize))
}

// The row word for `id`, as an Int (0 = dead or never registered) — the
// liveness probe the generated drain uses before touching the instance.
fn peek_base(cell: usize, id: u8) -> Int {
  Floor::load::<Int>(Floor::address_at(table(cell), 16::usize + id::usize * 8::usize))
}

// The row word for `id`, as the instance's region base. Read only behind a
// liveness check (`peek_base` / `must_base`) — a dead row is 0, never a base.
fn base_of(cell: usize, id: u8) -> usize {
  Floor::load::<usize>(Floor::address_at(table(cell), 16::usize + id::usize * 8::usize))
}

// The row word for `id`, RAISING when the row is dead — the send path's
// resolver (`plan_actor_state.md` §4: a send names an id; a dead id has no
// mailbox to enqueue into, and a silent drop would be unaccounted state).
fn must_base(cell: usize, id: u8) -> usize {
  guard_present(cell, id);
  base_of(cell, id)
}

// Register one spawned instance: mint the next id (they never recycle — a
// stale `ActorRef` must never alias a fresh instance), store the region base
// in its row, grow the live count, and hand the id back for the instance's
// header and its `ActorRef` (plan §5 step 4). Registering past the bounded
// capacity RAISES — bounded-everything, never a silent grow.
fn register(cell: usize, base: usize) -> u8 {
  let id = Floor::load::<Int>(Floor::address_at(table(cell), 0::usize)) + 1;
  guard_capacity(id);
  Floor::store::<Int>(Floor::address_at(table(cell), 0::usize), id);
  Floor::store::<usize>(Floor::address_at(table(cell), 16::usize + id::usize * 8::usize), base);
  bump_live(cell, 1);
  Floor::load::<u8>(Floor::address_at(table(cell), 0::usize))
}

// Deregister by id — the §3a hard kill's registry half (the region free is
// the caller's, which holds the base). Id 0 (a transient, never-registered
// actor) and an already-dead row are lawful no-ops: the row is already 0.
fn deregister(cell: usize, id: u8) -> Unit {
  drop_row(cell, id);
}

// The deregister body, in value position (every arm yields one word — the
// bootstrap match shape): a live row zeroes and the live count shrinks.
fn drop_row(cell: usize, id: u8) -> Int {
  match peek_base(cell, id) == 0 {
    true  -> 0
    false -> clear_row(cell, id)
  }
}

// Zero one live row and shrink the live count — `drop_row`'s live arm.
fn clear_row(cell: usize, id: u8) -> Int {
  Floor::store::<usize>(Floor::address_at(table(cell), 16::usize + id::usize * 8::usize), 0::usize);
  bump_live(cell, 0 - 1);
  0
}

// Adjust the live count by `d` — register (+1) and deregister (−1) share the
// one read-modify-write so the §3a exit probe can never disagree with itself.
fn bump_live(cell: usize, d: Int) -> Unit {
  Floor::store::<Int>(Floor::address_at(table(cell), 8::usize), Floor::load::<Int>(Floor::address_at(table(cell), 8::usize)) + d);
}

// The capacity guard, in statement position (LC10's sanctioned may-raise
// slots): the registry is a bounded table; a 65th live registration is the
// crash, never a grow (CLAUDE.md · bounded-everything).
fn guard_capacity(id: Int) -> Int {
  match id > 64 {
    true  -> Panic::raise(Registry::Full, "the Supervisor registry is full — 64 minted instance ids is the bounded v0 capacity; ids never recycle, so long-running spawn churn needs the wider-id slice")
    false -> 0
  }
}

// The liveness guard behind `must_base`: a send to a stopped (or never
// registered) instance has no mailbox to enqueue into — RAISE, never a
// silent drop (an unaccounted message would sit outside every declared bound).
fn guard_present(cell: usize, id: u8) -> Int {
  match peek_base(cell, id) == 0 {
    true  -> Panic::raise(Registry::Gone, "send to a dead actor id — the instance was stopped (or never registered); resolve ids fresh from a live `ActorRef`, never cache a region")
    false -> 0
  }
}
