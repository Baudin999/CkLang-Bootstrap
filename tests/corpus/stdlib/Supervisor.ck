// Supervisor — impl: the single-actor run protocol (FS7a), the
// program-substrate half of what `ck_rt_run_actor` does in Rust today:
// spawn (install + adopt the actor's arena) → run the compiled behavior →
// despawn (evict the cell, release the region wholesale). Ordinary CkLang —
// the lifecycle META EVENTS are FS7b's (over FS6's `Meta.ck`); this unit
// emits none, deliberately.
//
// `behavior` is the compiled `spawn` body's address — an OPAQUE `Int` handle,
// stated honestly: a fn-typed CkLang surface value is LC8's (closures); until
// it lands, the COMPILER passes the hoisted behavior's `FuncAddr` here and the
// three `= intrinsic` fns below are the floor operations CkLang cannot spell:
//
//   dispatch(behavior)  →  CallIndirect(behavior, () -> Unit)   (LC7's pair)
//   adopt(region)       →  store region into the current-arena cell
//   evict()             →  clear the current-arena cell
//
// Each is desugared BY THE LOWERING PASS at its call site
// (`ck_lower::lower::supervisor_lower` — the documented special-form
// precedent set by `Alloc` → `Call(Arena::alloc)` at FS5-Arena); no codegen
// target exists, so a call surviving to codegen is an honest error. `grep
// intrinsic` still enumerates the trusted floor.
//
// Arena protocol: `run` installs the actor's arena itself (Arena.ck acquires
// the one fixed region and writes its header) and adopts it into the cell so
// every allocation the behavior makes lands in it; the release length is read
// back from the region's own header word 1 (never a duplicated size
// constant). Reclaim is WHOLESALE — one `munmap`, no per-object free
// (no-GC). Both teardown steps ride `defer`, so they run on the crash path
// too (LC10: a raise escaping the behavior still evicts and releases before
// propagating to the entry boundary).

mod Supervisor

// Run one actor lifecycle: install + adopt the arena, run the behavior,
// evict + release. `behavior` is the compiled spawn body's address handle.
fn run(behavior: Int) -> Unit {
  let arena = Arena::install();
  let capacity = Memory::load::<Int>(Memory::handle_at::<Int>(arena, 8));
  adopt(arena);
  defer Memory::os_release(arena, capacity);
  defer evict();
  dispatch(behavior);
}

// Call the compiled behavior through its address (pass-lowered to LC7's
// CallIndirect under the no-arg Unit signature).
fn dispatch(behavior: Int) -> Unit = intrinsic

// Install `region` as the current arena (pass-lowered to a store into the
// one-word `ck_arena_cell`).
fn adopt(region: Region) -> Unit = intrinsic

// Clear the current arena (pass-lowered to a zero store into the cell).
fn evict() -> Unit = intrinsic
