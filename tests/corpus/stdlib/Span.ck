// Span — the view path. Canonical spec:
// docs/impl/memory-model/buffers-and-spans.md (status there: proposed),
// docs/impl/memory-model/M5-spans.md.
//
// A span is the read-only DUAL of a buffer. Where `Buffer<T>` is write-only
// scratch that you fill and `freeze` into an owned value (Buffer.ck), a
// `Span<T>` is a `(handle, length)` VIEW into memory something else already
// owns — a substring, a sub-slice, a token — produced WITHOUT allocating.
// Building and viewing are the two halves a real program (a parser, a codec,
// a serializer) spends its allocation budget on; buffers make the build path
// cheap, spans make the view path cheap. The motivating case is in-repo: the
// route/ corpus parser allocates a fresh String per literal and placeholder;
// over spans those segments borrow slices of the original pattern, parsing
// with zero allocation.
//
// --- What sits BELOW Span -------------------------------------------------
//
// A span's first component is a pointer-like thing. CkLang does NOT expose a
// raw machine pointer at the surface: a raw address is unstable across runs
// and would break the record/replay determinism the memory model is built
// on (determinism-and-observability.md). The primitive under a span is an
// arena-relative DETERMINISTIC HANDLE — a stable, replayable reference into
// an actor arena — provided by the Floor IR / runtime as a codegen
// intrinsic, the same way the `u8`/`Char` scalars are (Primitives.ck). It is
// below even `newtype`: there is nothing in CkLang to build it from. So
// `Span<T>` is the LOWEST view EXPRESSIBLE in CkLang, and its opaque body
// (handle + length) is compiler-provided.

mod Span

// --- Span<T> — a borrowed, read-only view ---------------------------------
//
// Opaque-bodied primitive, so `newtype`. Deliberately carries NO type-level
// `size` bound, unlike `List<T, size>` / `String<size>`: bounded-everything
// is an arena-SIZING rule (every allocation's footprint is known at compile
// time — bounded-collections lock). A span allocates NOTHING; it borrows. So
// it is exempt by construction, not in violation — its length is a runtime
// value, bounded above by the `size` of whatever it views. (DESIGN POSITION
// — flag if you want spans bounded too.)
newtype Span<T>

// --- Lifetime: stack-only, no borrow checker ------------------------------
//
// The one hard property: a span MUST NOT outlive what it views. The chosen
// mechanism (lightest that works — buffers-and-spans.md) is the C# `Span<T>`
// `ref struct` discipline: a span may not be stored in a field, boxed,
// captured by a closure, sent to another actor, or returned past the owner's
// frame. That restriction ALONE gives memory-safe zero-copy views with NO
// borrow checker and no lifetime annotations — and it mirrors the buffer's
// own rules exactly (not sendable, not a value, copy/freeze to persist).
//
// This is the genuinely-open part you flagged: the restriction is enforced
// by a CHECKER, not spelled in this declaration's syntax — there is no
// lifetime keyword here, just as `Buffer`'s move-on-`freeze` and
// not-sendable rules are checker-enforced, not syntactic. The capability-
// tracked-borrow fallback (a short-lived `box` under the capability lattice)
// is held in reserve if stack-only proves too tight.

// --- Operation surface (DEFERRED) -----------------------------------------
//
// DEFERRED on DESIGN, not grammar (the grammar excuse is stale — an opaque
// `newtype`'s ops are written today as `intrinsic` bodies, see Buffer.ck).
// Span itself is proposed-status, and two of the four ops are not writable as
// real code yet: `get` returns `T or OutOfBounds` but no `OutOfBounds` error
// type is designed, and `to_owned`'s `size` reopens the bound fork below. So
// the contract is held here until Span locks. A span has a READ side (the
// buffer has none); it is minted by slicing an owner (`xs.slice(a, b)`),
// never by a `Span::new()` static:
//
//   fn len<T>(s: Span<T>) -> usize
//   fn get<T>(s: Span<T>, i: usize) -> T or OutOfBounds   // by ELEMENT/byte offset, never char position
//   fn slice<T>(s: Span<T>, a: usize, b: usize) -> Span<T>  // sub-span of a span; still zero-copy
//
// The escape hatch — materialise a borrowed view into an owned value when it
// must persist past the frame (allocates; `Alloc<Ctx>` compiler-attached):
//
//   fn to_owned<T, size: Size>(s: Span<T>) -> List<T, size>
//
// FLAG: `to_owned`'s `size` reopens the bound question (String.ck) — the
// owned target is bounded, but the span's length is runtime; the bound
// likely inherits from the source value's `size`. Decide alongside the
// bare-`String` default-size question.
//
// Iteration is via the `Iter` trait (type_collections.md), so `for x in
// span` works without materialising.

// --- StrSpan — the text view, DEFERRED ------------------------------------
//
// A view INTO a `String` is a UTF-8 byte view that keeps the text invariant,
// so it is its own newtype `StrSpan` — NOT `Span<u8>` and NOT `Span<Char>` —
// exactly as `String` is distinct from `Bytes` (String.ck / Bytes.ck). It is
// what `String::slice` returns in the span arm of the fork. It carries the
// same stack-only discipline and a `to_owned -> String<size> or EmptyString`
// escape hatch. Lands in its own module (StrSpan.ck) once String's slice
// surface locks — referenced ahead of time by String.ck.
