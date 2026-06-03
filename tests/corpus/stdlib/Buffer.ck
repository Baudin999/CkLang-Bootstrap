// Buffer — the mutable build primitive. Canonical spec:
// docs/stdlib/type_buffer.md, docs/impl/memory-model/buffers-and-spans.md.
//
// A buffer is the mutable builder for an immutable value: you `push` into it
// cheaply, then `freeze` it ONCE into the immutable value it was building.
// Buffers are the primitive directly above the floor (Primitives.ck) and
// directly *under* the collection and string types — a `List<T, size>` is
// what a `Buffer<T, size>` freezes to, and a `String<size>` is what a
// `StringBuf<size>` freezes to. They are specified first because everything
// that *constructs* a value does so by filling a buffer and freezing it.
//
// Why explicit (not a compiler "as-if" optimiser): `acc = acc + [x]` in a
// loop is O(n²) and honest about it; a covert optimiser that mutated in
// place when it could prove linearity would make the same source O(1) or
// O(n) with no marker telling you which — exactly the covert-cost cliff the
// language refuses. A buffer makes the amortised-O(1) path visible and
// greppable (`grep Buffer`, `grep 'let mut'`). The rule that falls out:
//   - combine a FIXED number of values  -> `+`            (O(total), one shot)
//   - accumulate an UNKNOWN number       -> a Buffer, freeze once
//
// Locked contract (type_buffer.md): write-only (no read side — no `buf[i]`,
// no iteration, no `first()`); `freeze` CONSUMES the buffer (a move,
// zero-copy: storage flips uniq -> imm); buffers are `let mut`-marked and
// NOT sendable; not a value type (no Eq/Hash/Ord/Show — compare the frozen
// result). Allocation is the compiler-attached `Alloc<Ctx>` marker, never
// spelled by hand (Alloc.ck); OOM on `push` is the R11 upcall, so the
// surface has NO error arm.

mod Buffer

// --- Buffer<T, size> — builds a List<T, size> -----------------------------
//
// A `record`, NOT a `newtype` — and this is the load-bearing consequence of
// "the stdlib is CkLang." A `newtype` is opaque, so its operations could only
// be `intrinsic` (runtime-provided); but a buffer's ops ARE writable in
// CkLang over the Memory.ck floor (below), so the type must expose the fields
// those ops read — i.e. a `record`. The general rule that falls out: `newtype`
// is reserved for the irreducible floor whose representation is genuinely
// below CkLang (Region, Handle — Memory.ck); everything implementable in
// CkLang is a `record` over that floor, and its user-facing OPACITY rides on
// field PRIVACY (module-private fields — privacy spelling still open), not on
// `newtype`. Buffer is the first worked example.
//
// The fields: `region` is the backing block from the Memory floor; `len` is
// how many `T`s have been pushed. Capacity is the type-level `size` (no `cap`
// field) — the bound IS the capacity, reserved exactly up front, so the
// type_buffer.md `with_capacity` folds away (the freeze target `List<T, size>`
// is bounded, so the builder must know `size` too; bounded-everything, locked
// 2026-05-28). A buffer instance always lives in a `uniq` binding (`let mut`),
// which is what licenses the in-place `with mut` writes below and forbids
// aliasing/sending it (capabilities.md); `record` describes its shape, the
// binding's capability governs its mutation.
record Buffer<T, size: Size> {
  region: Region,
  len:    usize,
}

// --- Operation surface (CkLang over the Memory floor) ---------------------
//
// `new` is the only static — `Buffer::<T, size>::new()`. The instance
// operations take the buffer first; the `.` sugar (`buf.push(x)`) desugars to
// the `Buffer::push(buf, x)` root form (syntax.md · method-call sugar). Every
// mutating op writes the buffer in place with `with mut` (syntax.md ·
// Mutation) — legal because `buf` is `uniq` — and returns `Unit`; only
// `freeze` consumes it. `Alloc<Ctx>` is compiler-attached to the bodies that
// allocate (`new`) — never spelled here.
//
// NOTE on `size`. The lowercase type param `size: Size` IS an immutable field
// of the record (named-lowercase-param = field + type identity, the five-
// keyword carve-up), so the bodies read it as `buf.size` — ordinary field
// access, no special const-generic-in-value form. It is never written (only
// `len` is `with mut`-patched), so it is immutable in practice as well as by
// the binding. The one place the type-level value is still needed as a number
// is `new`, to size the freshly-acquired region (`size_of * size`); that, plus
// the `buf.len < buf.size` comparison mixing `usize` and `Size`, is why `new`
// widens the `Size`-typed bound to `usize` explicitly. (`Size` is `u16` as of
// 2026-06-03 — Primitives.ck. `usize` was the competing width for exactly
// these arithmetic sites, but the type-level slot stays compact and the few
// sites widen, rather than `Size` itself growing to eight bytes.)

// `new` reserves the backing block. Under `Alloc<Ctx>` the block is reserved
// from the actor's scratch arena (compiler-attached); expressed standalone
// here it acquires a region sized to exactly the bound — the "arenas exact-
// sized" payoff. The fresh buffer is empty (`len: 0`).
fn new<T, size: Size>() -> Buffer<T, size> {
  Buffer {
    region: Memory::os_acquire(Memory::size_of::<T>() * size),
    len:    0,
  }
}

// `push` stores `x` in the next slot and bumps `len` in place. Past the bound
// it is the catastrophic OOM path (Panic::raise — the R11 upcall), not a
// silently-growing allocation: the bound is a hard ceiling.
fn push<T, size: Size>(buf: Buffer<T, size>, x: T) -> Unit {
  match buf.len < buf.size {
    false -> Panic::raise(OutOfMemory {}, "buffer filled past its bound")
    true  -> {
      let slot = Memory::handle_at::<T>(buf.region, buf.len * Memory::size_of::<T>());
      Memory::store(slot, x);
      buf with mut { len: buf.len + 1 }
    }
  }
}

// `push_all` appends every element of `xs`, reusing `push` (so the bound check
// rides along per element). `for` evaluates to `Unit`.
fn push_all<T, size: Size>(buf: Buffer<T, size>, xs: List<T, size>) -> Unit {
  for x in xs {
    buf.push(x);
  }
}

// `len` reads the live count.
fn len<T, size: Size>(buf: Buffer<T, size>) -> usize {
  buf.len
}

// `clear` resets the length to zero, keeping the region for reuse — the
// allocation is retained, only the cursor rewinds.
fn clear<T, size: Size>(buf: Buffer<T, size>) -> Unit {
  buf with mut { len: 0 }
}

// `freeze` is the one capability TRANSITION (`uniq -> imm`): it consumes `buf`
// and hands its region to a fresh immutable `List<T, size>` with no copy. The
// data move is trivial — the list adopts `buf.region` and `buf.len` — but the
// target `List` is an opaque builtin today (its CkLang representation lands
// with type_collections in its own module), so freeze is the SOLE remaining
// `intrinsic` here. When `List` lands as a `record` over the floor it reduces
// to `List { region: buf.region, len: buf.len }`, and the `uniq -> imm` move
// (buf dead after) is enforced by the ownership pass (M4), not by a copy.
// `List<T, size>` is NOT split into empty/non-empty (the deliberate non-
// uniformity with String) — an empty buffer freezes to `[]`.
fn freeze<T, size: Size>(buf: Buffer<T, size>) -> List<T, size> {
  intrinsic
}

// `StringBuf` (the text builder that freezes to `String`) and `BytesBuf`
// (the `Bytes` builder, deferred) live in their own modules — StringBuf.ck —
// because two types cannot share one module's `new`/`push`/`freeze` (that
// would be a function overload, allowed only inside `effect` declarations,
// per Panic.ck). They share this contract; they do not share a namespace.
