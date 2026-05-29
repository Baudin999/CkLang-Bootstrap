// Memory — the irreducible floor. Canonical spec: docs/impl/memory-model/.
//
// This is the true bottom of the tower, below Arena, Buffer, Span, String.
// Everything in the stdlib is CkLang lowered through HIR -> Floor IR ->
// Cranelift; this file is where that recursion STOPS. The handful of `fn`s
// here have an `intrinsic` body: not a CkLang expression, but a marker that
// codegen lowers the call 1:1 to a single Cranelift instruction (a `load`, a
// `store`) or one OS call (the `mmap`-style region acquire). They are the
// ONLY fns in the whole stdlib with no CkLang body — every other operation,
// Arena.alloc included, is ordinary CkLang built on top of these.
//
// PROPOSED SYNTAX (the thing to review): a function whose body is the bare
// word `intrinsic` is codegen-provided. `intrinsic` becomes a reserved body
// form — greppable (`grep intrinsic` enumerates the entire trusted floor),
// and the signature above it IS the contract codegen must honour. There is
// no raw machine pointer at the surface (it would break record/replay
// determinism); the pointer is the typed `Handle<T>` below, an arena-
// relative offset the runtime can replay.

mod Memory

// --- The two opaque floor types -------------------------------------------
//
// `Region` is a raw, untyped block of bytes the OS handed us (the one
// syscall floor). `Handle<T>` is the "pointer": a typed, arena-relative
// reference to a `T` living inside a Region. Both are opaque primitives —
// `newtype` with a compiler-provided body — because their representation
// (an address/offset the runtime owns) is below anything CkLang can spell.
newtype Region
newtype Handle<T>

// --- The irreducible intrinsics -------------------------------------------
//
// `os_acquire` asks the OS for `bytes` of fresh memory (the mmap floor). On
// failure it is the catastrophic OOM path (R11 upcall), so there is no error
// arm here — codegen wires the upcall.
fn os_acquire(bytes: usize) -> Region {
  intrinsic
}

// `size_of` is the compile-time byte size of `T` — codegen knows every
// type's layout, so this folds to a constant. Turbofished at the call site
// (`Memory::size_of::<u8>()`) since there is no value argument to infer from.
fn size_of<T>() -> usize {
  intrinsic
}

// `handle_at` forms a typed handle to offset `byte_offset` within `base`.
// This is pointer arithmetic, the one place it exists — confined to the
// floor, never exposed above Arena.
fn handle_at<T>(base: Region, byte_offset: usize) -> Handle<T> {
  intrinsic
}

// `load` reads the `T` the handle points at; `store` writes one. These are
// the Cranelift `load`/`store` instructions, nothing more.
fn load<T>(at: Handle<T>) -> T {
  intrinsic
}

fn store<T>(at: Handle<T>, value: T) -> Unit {
  intrinsic
}
