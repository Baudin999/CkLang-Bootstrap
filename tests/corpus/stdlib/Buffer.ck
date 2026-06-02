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
// Opaque-bodied primitive: the backing storage layout is the runtime's
// concern, so `newtype` is the keyword (a `record` would expose fields). The
// `size` parameter is the type-level MAX capacity — the same bound the
// frozen `List<T, size>` carries (bounded-everything, locked 2026-05-28).
//
// DESIGN INFERENCE — FLAG FOR REVIEW: type_buffer.md predates the
// bounded-everything lock and shows an unbounded `Buffer<T>` with a runtime
// `with_capacity(n: Int)`. Since the freeze target is `List<T, size>` (no
// bare `List<T>` is accepted), the buffer building it must know `size` too —
// hence `Buffer<T, size>`. Two consequences I am proposing, for you to
// challenge:
//   1. `with_capacity` FOLDS AWAY. The type-level `size` IS the capacity;
//      the arena reserves exactly `size` up front (this is precisely the
//      "bounds compose -> arenas exact-sized" payoff). There is nothing left
//      for `with_capacity` to choose, so it is dropped from the surface.
//   2. Pushing past `size` is the OOM/overflow path (R11 upcall), not a
//      silently-growing allocation — the bound is a hard ceiling.
newtype Buffer<T, size: Size>

// --- Operation surface ----------------------------------------------------
//
// `new` is the only static — `Buffer::<T, size>::new()`. The instance
// operations take the buffer first; the `.` sugar (`buf.push(x)`) desugars
// to the `Buffer::push(buf, x)` root form (syntax.md · method-call sugar).
// `Alloc<Ctx>` is compiler-attached to every body that allocates — never
// written here. `freeze` consumes `buf` (move, zero-copy) and yields the
// immutable list; `List<T, size>` is NOT split into empty/non-empty (the
// deliberate non-uniformity with String) — an empty buffer freezes to `[]`.
//
// Bodies are `intrinsic`, exactly as on the Memory.ck floor: a `Buffer` is an
// opaque `newtype` whose backing storage cannot be reached or destructured
// from CkLang, so its operations are runtime-provided and lowered 1:1 by
// codegen (Memory.ck · "intrinsic"). `intrinsic` is not yet a resolved body
// form, so each occurrence traps E0301 today (trap.md) and ratchets away when
// codegen learns to bind it — the same gap, and the same ratchet, the Memory
// intrinsics already carry.
fn new<T, size: Size>() -> Buffer<T, size> {
  intrinsic
}

fn push<T, size: Size>(buf: Buffer<T, size>, x: T) -> Unit {
  intrinsic
}

fn push_all<T, size: Size>(buf: Buffer<T, size>, xs: List<T, size>) -> Unit {
  intrinsic
}

fn len<T, size: Size>(buf: Buffer<T, size>) -> usize {
  intrinsic
}

fn clear<T, size: Size>(buf: Buffer<T, size>) -> Unit {
  intrinsic
}

fn freeze<T, size: Size>(buf: Buffer<T, size>) -> List<T, size> {
  intrinsic
}

// `StringBuf` (the text builder that freezes to `String`) and `BytesBuf`
// (the `Bytes` builder, deferred) live in their own modules — StringBuf.ck —
// because two types cannot share one module's `new`/`push`/`freeze` (that
// would be a function overload, allowed only inside `effect` declarations,
// per Panic.ck). They share this contract; they do not share a namespace.
