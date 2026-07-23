// ⚠ NOT CORRECT (architecture): this is the single-actor RUN PROTOCOL form.
// The vision is that the Supervisor is an ACTOR — the root actor, with its own
// arena + mailbox + a receive loop over child lifecycle events — spawned as
// `Supervisor::spawn()` and driven by `supervisor.run(Main)` from `Bootstrap.ck`
// SOURCE, not a flat `fn run(behavior: Int)` reached from a driver-synthesized
// entry. See docs/bootstrap.md §§2–3. STILL NEEDS TO BE BUILT.
// (Also stale below: the `ck_rt_run_actor` / "in Rust today" phrasing — `ck_rt`
// was deleted at FS8; there is zero Rust at runtime, everything here is CkLang.)
//
// Supervisor — impl: the single-actor run protocol (FS7a + FS7b), what
// `ck_rt_run_actor` does in Rust today: spawn (install + adopt the actor's
// arena) → run the compiled behavior → despawn (evict the cell, release the
// region wholesale) — WITH the lifecycle + arena meta events over FS6's
// `Meta.ck` (FS7b), so the freestanding actor's stream is shape-identical to
// the libc actor's: ActorSpawned (root) → ActorSpawned (child) → [behavior]
// → [ActorCrashed on the crash path] → ActorDespawned → ArenaHighWater →
// ArenaReclaimed.
//
// `behavior` is the compiled `spawn` body's address — an OPAQUE `Int` handle,
// stated honestly: a fn-typed CkLang surface value is LC8's (closures); until
// it lands, the COMPILER passes the hoisted behavior's `FuncAddr` here and
// the four `= intrinsic` fns below are the floor operations CkLang cannot
// spell:
//
//   dispatch(behavior)   →  CallIndirect(behavior, () -> Unit)   (LC7's pair)
//   adopt(region)        →  store region into the current-arena cell
//   evict()              →  clear the current-arena cell
//   raise_word(offset)   →  load one word of the raise cell (LC10's
//                           `ck_raise_cell`; offset is a compile-time
//                           constant — 0 = the pending tag, 40/48/56 = the
//                           raise site's file/start/end words)
//
// Each is desugared BY THE LOWERING PASS at its call site
// (`ck_lower::lower::supervisor_lower` — the documented special-form
// precedent set by `Alloc` → `Call(Arena::alloc)` at FS5-Arena); no codegen
// target exists, so a call surviving to codegen is an honest error. `grep
// intrinsic` still enumerates the trusted floor.
//
// SINGLE-ACTOR IDs, stated honestly: the root supervisor is actor 0 and the
// one child is actor 1 — the same ids the libc floor assigns
// (`ck_rt::single_actor_lifecycle`). The constants are inlined at the emit
// call sites; the multi-actor slice parameterizes them.
//
// Arena protocol: `run` installs the actor's arena itself (Arena.ck acquires
// the one fixed region and writes its header) and adopts it into the cell so
// every allocation the behavior makes lands in it. Teardown rides ONE
// `defer teardown(arena, capacity)`, so it runs on BOTH exits (LC10 — a
// raise escaping the behavior still despawns, reports, and reclaims before
// the boundary reports): read the high water off the region's own header
// (cursor − 16, the two header words — the bump arena never frees, so the
// teardown cursor IS the peak, measured, never fabricated), emit the despawn
// pair for this exit (the raise cell's pending tag distinguishes crash from
// normal — `raise_word(0)` ≠ 0 means a raise is in flight), emit the high
// water, then evict + release (wholesale — one `munmap`, no per-object free,
// no-GC) and emit the reclaim. The release length is read back from the
// region's own header word 1 (never a duplicated size constant).

mod Supervisor

// --- Single-actor spawn protocol (the spawn-kernel slice) ------------------
//
// The minimal spawner/registry for the ONE empty/literal actor case. Bootstrap
// (`Bootstrap.ck`) names the first actor and drives it: `begin()` emits the two
// spawn events, then Bootstrap calls the actor's `spawn` slot directly (an
// ordinary static call — the slot-fn law), then `finish()` emits the despawn +
// the two arena observations. No behavior-address handle, no arena-cell
// intrinsics, no scheduler cycle: an empty spawn allocates nothing, so the
// high water is honestly 0 and there is nothing to dispatch through a pointer.
// The multi-actor registry, the arena install/adopt, and the crash path are
// later slices (the `run`/`teardown` protocol below is the vision, not yet
// wired).

// Emit the two spawn events: the root supervisor (actor 0, no parent), then the
// first child actor (actor 1, parented to the root). Single-actor ids, stated
// honestly — the multi-actor slice parameterizes them.
fn begin() -> Unit {
  Meta::spawned_root();
  Meta::spawned(1, 0);
}

// Emit the child's despawn + the two arena observations, in the libc floor's
// event order (despawn, then high water, then reclaim). The empty spawn body
// allocates nothing, so the high water is a measured-honest 0.
fn finish() -> Unit {
  Meta::despawned(1, 0);
  Meta::arena_high_water(1, 0);
  Meta::arena_reclaimed(1);
}

// Spin up an actor GENERICALLY — `Supervisor::spawnActor::<Counter::Counter>()`
// returns a `Mailbox<Counter>`, a mailbox FOR that actor, and it is the SAME two
// lines for ANY actor `T`. "Spinning an actor up by allocating its memory is what
// a supervisor does, for any actor; `spawn` is just the init we run after"
// (owner) — so the GENERIC step is the allocation: `Mailbox::install::<T>()`
// reserves `T`'s inbox, sized from `T` (its receive set, transparently). The `T`
// turbofish forwards to `install`'s (cross-module monomorphization, the
// `generic_cross_module` precedent), so the caller never repeats the
// spawn/install dance the raw `dummy_supervisor` wrote by hand.
//
// `T`'s `spawn` INIT (run after) is empty for the actors here, so there is
// nothing to run; running a NON-empty init generically needs slot dispatch
// through the type parameter (`T::spawn()`) — a resolver step not yet built, so
// the init call is omitted rather than faked.
fn spawnActor<T>() -> Mailbox<T> {
  Mailbox::install::<T>()
}

// Run one actor lifecycle: emit the two spawn events, install + adopt the
// arena, register the teardown (events + evict + release, both exits), and
// run the behavior. `behavior` is the compiled spawn body's address handle.
fn run(behavior: Int) -> Unit {
  Meta::spawned_root();
  Meta::spawned(1, 0);
  let arena = Arena::install();
  let capacity = Floor::load::<Int>(Floor::address_at(arena, 8::usize));
  adopt(arena);
  defer teardown(arena, capacity);
  dispatch(behavior);
}

// The despawn half, on BOTH exits (`defer`): high water off the region
// header (cursor − 16), the despawn pair for this exit, the high-water
// event, then evict + wholesale release + the reclaim event — the libc
// floor's exact event order (despawn before the two arena events, reclaim
// event after the region is actually freed).
fn teardown(arena: Region, capacity: Int) -> Unit {
  let high_water = Floor::load::<Int>(Floor::address_at(arena, 0::usize)) - 16;
  exit_events(raise_word(0));
  Meta::arena_high_water(1, high_water);
  evict();
  Alloc::os_release(arena);
  Meta::arena_reclaimed(1);
}

// The exit's despawn pair: a clear raise cell (`pending` = 0) is the normal
// exit — `ActorDespawned { Normal }`; a pending tag means the behavior's
// raise is still in flight (the propagation walk is running this teardown),
// so the crash is recorded first, exactly as the libc floor orders it.
// Returns a dummy `0` (the bootstrap's value-position `match` shape — every
// arm yields one word, the Arena.ck precedent; the caller discards it).
fn exit_events(pending: Int) -> Int {
  match pending == 0 {
    true  -> normal_events()
    false -> crash_events(1)
  }
}

// The normal exit's event: `ActorDespawned { Normal }` (wire reason 0).
fn normal_events() -> Int {
  Meta::despawned(1, 0);
  0
}

// The crash pair: `ActorCrashed` with the raise cell's REAL site words
// (file/start/end at cell offsets 40/48/56 — the `ck_raise_cell` layout law),
// then `ActorDespawned { Crashed }` (wire reason 2). The `error`/`hint`
// strings ship empty (Meta.ck's declared residue); the stderr report at the
// entry boundary still carries both in full.
fn crash_events(actor_id: Int) -> Int {
  Meta::crashed_at(actor_id, raise_word(40), raise_word(48), raise_word(56));
  Meta::despawned(actor_id, 2);
  0
}

// Call the compiled behavior through its address (pass-lowered to LC7's
// CallIndirect under the no-arg Unit signature).
fn dispatch(behavior: Int) -> Unit = intrinsic

// Install `region` as the current arena (pass-lowered to a store into the
// one-word `ck_arena_cell`).
fn adopt(region: Region) -> Unit = intrinsic

// Clear the current arena (pass-lowered to a zero store into the cell).
fn evict() -> Unit = intrinsic

// Read one word of the raise cell at compile-time-constant `byte_offset`
// (pass-lowered to `Load(RaiseSlot, offset)` — LC10's `ck_raise_cell`
// layout law; offset 0 is the pending tag, 0 = no raise in flight).
fn raise_word(byte_offset: Int) -> Int = intrinsic
