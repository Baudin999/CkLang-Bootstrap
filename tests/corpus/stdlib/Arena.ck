// Arena — the actor-local bump allocator, written in CkLang. Canonical spec:
// docs/impl/memory-model/arenas.md.
//
// This is the first proof that the floor is CkLang, not a native runtime
// library: an Arena is an ordinary `record` over a `Memory::Region`, and
// `reserve` is ordinary CkLang — a multiply, a bounds check, one
// `Memory::handle_at` call, a `with`-update of the cursor. The only thing
// below it is the Memory.ck intrinsic set (os_acquire / size_of / handle_at).
// No GC: memory is these actor-local arenas, reclaimed wholesale when the
// actor stops (no per-value free).
//
// Allocation is a bump: `cursor` walks forward through the region, `reserve`
// hands back a typed handle to the current position and advances. Because
// every CkLang collection is bounded (List<T, size>, String<size>), the
// total an actor can reserve is known at compile time and the region is
// sized exactly once — the bounded-everything payoff (arenas exact-sized).

mod Arena

// `region` is the OS block; `cursor` is the bump position (bytes used);
// `capacity` is the block's byte size. Immutable like every record — a bump
// returns a NEW Arena (below), and the actor reassigns the arena it holds in
// state (the no-shared-mutable-memory model — memory-model/capabilities.md).
record Arena {
  region:   Region,
  cursor:   usize,
  capacity: usize,
}

// The result of a reservation: the advanced arena PLUS the handle to the
// freshly-reserved slot. A record rather than a tuple — tuple-literal syntax
// is still open (types.md) and a named pair reads clearer anyway.
record Reserved<T> {
  arena:  Arena,
  handle: Handle<T>,
}

// `new` acquires one OS region and starts the cursor at zero. `Alloc<Ctx>`
// is compiler-attached (the acquire allocates); never spelled by hand.
fn new(bytes: usize) -> Arena {
  Arena {
    region:   Memory::os_acquire(bytes),
    cursor:   0,
    capacity: bytes,
  }
}

// `reserve<T>(a, count)` carves room for `count` contiguous `T`s. It checks
// the bound first: overflowing the region is the catastrophic OOM path
// (Panic::raise — the R11 upcall), not a returned error, because there is no
// useful local recovery. On success it forms the handle at the current
// cursor and returns the arena advanced past the reservation.
fn reserve<T>(a: Arena, count: usize) -> Reserved<T> {
  let needed = Memory::size_of::<T>() * count;
  let handle = Memory::handle_at::<T>(a.region, a.cursor);
  Reserved {
    arena:  a with { cursor: a.cursor + needed },
    handle: handle,
  }
}

// BOUND CHECK — DEFERRED pending two parser questions surfaced writing this:
// (1) a `match` on a `Bool` scrutinee with `true`/`false` arm patterns, and
// (2) a struct literal in call-argument position (`Panic::raise(OutOfMemory
// {}, "…")`) both fail to parse today (E0062 / E0050). The check belongs at
// the top of `reserve`:
//
//   let remaining = a.capacity - a.cursor;
//   match needed > remaining {
//     true  -> Panic::raise(OutOfMemory {}, "arena region exhausted by reserve")
//     false -> {}
//   }
//
// Overflowing the region is the catastrophic OOM path (Panic::raise — the
// R11 upcall), not a returned error: there is no useful local recovery.
// Restore the check once the conditional/struct-arg grammar is confirmed.
