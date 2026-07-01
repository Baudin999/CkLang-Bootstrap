// Arena — impl: the bump-allocate bodies. Public surface (record Arena /
// Reserved, the `new` / `reserve` signatures) + prose in Arena.ckh. Ordinary
// CkLang over the Memory.ck floor — the proof that the allocator is not a
// native runtime library. The cross-module `Memory::*` / `Panic` / `OutOfMemory`
// refs resolve to nothing single-file (E0301) until the stdlib-unit closure
// lands.

mod Arena

// `new` acquires one OS region and starts the cursor at zero. `Alloc<Ctx>` is
// compiler-attached (the acquire allocates); never spelled by hand.
fn new(bytes: usize) -> Arena {
  Arena {
    region:   Memory::os_acquire(bytes),
    cursor:   0,
    capacity: bytes,
  }
}

// `reserve<T>(a, count)` carves room for `count` contiguous `T`s. The bound
// check IS the result: the `true` arm raises the catastrophic OOM path
// (`Panic::raise` — the R11 upcall, `Nothing` coerces into `Reserved<T>`); the
// `false` arm forms the handle at the current cursor and returns the arena
// advanced past the reservation. The check is the tail `match`, not a
// statement-position one — statement-position `match` does not parse yet (E0036).
fn reserve<T>(a: Arena, count: usize) -> Reserved<T> {
  let needed = Memory::size_of::<T>() * count;
  let remaining = a.capacity - a.cursor;
  match needed > remaining {
    true  -> Panic::raise(Error::OutOfMemory {}, "arena region exhausted by reserve")
    false -> Reserved {
      arena:  a with { cursor: a.cursor + needed },
      handle: Memory::handle_at::<T>(a.region, a.cursor),
    }
  }
}
