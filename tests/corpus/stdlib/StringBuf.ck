// StringBuf — the mutable builder for text. Canonical spec:
// docs/stdlib/type_buffer.md (the buffer contract), docs/stdlib/type_strings.md.
//
// `StringBuf<size>` accumulates UTF-8 TEXT and freezes to a `String<size>`.
// It is the sibling of `Buffer<T, size>` (Buffer.ck) under one shared
// contract — write-only, `freeze`-consumes (move, zero-copy), `let mut`-
// marked, not sendable, not a value type, `Alloc<Ctx>` compiler-attached,
// OOM is the R11 upcall — but it is a SEPARATE module because two types
// cannot share one module's `new`/`push`/`freeze` (function overloading is
// allowed only inside `effect` declarations — Panic.ck).
//
// It is deliberately NOT `Buffer<Char, size>`. Text is UTF-8 bytes (1–4 per
// char), not a `Char` array, so its store and its freeze target both differ
// from a generic `Buffer` (type_buffer.md · "The shared contract"). This is
// the concrete reason the user's first sketch — `type String = Buffer<Char,
// size>` — does not hold: the builder under `String` is not a Char buffer,
// and `String` is the FROZEN value, not the builder.

mod StringBuf

// `size` is the max BYTE length of the frozen string. The opaque body (the
// UTF-8 byte store) is the runtime's concern, so `newtype` is the keyword.
newtype StringBuf<size: Size>

// --- Operation surface (DEFERRED) -----------------------------------------
//
// DEFERRED for the same reason as Buffer.ck: a bodyless `fn` parses only
// inside an `effect`/`trait` block, not at module top level (E0035). The
// intrinsic signatures, as the locked contract:
//
//   fn new<size: Size>() -> StringBuf<size>
//   fn push<size: Size>(buf: StringBuf<size>, c: Char) -> Unit
//   fn push_str<size: Size>(buf: StringBuf<size>, s: String<size> or EmptyString) -> Unit
//   fn len<size: Size>(buf: StringBuf<size>) -> usize
//   fn clear<size: Size>(buf: StringBuf<size>) -> Unit
//   fn freeze<size: Size>(buf: StringBuf<size>) -> String<size> or EmptyString
//
// `new` is the only static; `with_capacity` folds away (the type-level
// `size` IS the byte capacity, reserved exactly up front — DESIGN INFERENCE,
// flagged in Buffer.ck). `push` appends one char (1–4 UTF-8 bytes); `len` is
// a BYTE count (char count not tracked while building). `push_str` takes
// `String<size> or EmptyString` (not just `String`) so a maybe-empty value
// forwards straight in; an empty piece contributes nothing.
//
// `freeze` consumes `buf` (move, zero-copy) and yields `String<size> or
// EmptyString` — NOT bare `String` — because a buffer that received no
// pushes built nothing, and the empty case is its own type (String.ck). The
// caller must handle, or match away, the empty arm. This shape difference
// from `Buffer::freeze` (a plain `List<T, size>` including `[]`) is the
// String/List empty-handling asymmetry, surfaced exactly at the freeze.

// --- BytesBuf — DEFERRED --------------------------------------------------
//
// `BytesBuf<size>` is the same builder for `Bytes` (String.ck), freezing to
// an immutable `Bytes`. It follows this contract exactly and lands with the
// rest of `Bytes` (type_buffer.md · "What is pending").
