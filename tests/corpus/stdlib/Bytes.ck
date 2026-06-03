// Bytes — an immutable byte sequence. Canonical spec:
// docs/stdlib/type_strings.md#bytes (status: sketched).
//
// `Bytes<size>` is the raw-byte sibling of `String<size>`: same floor (`u8`),
// no encoding promise. Where `String` is UTF-8 text that is structurally
// non-empty and indexed by character, `Bytes` is arbitrary bytes, MAY be
// empty (it is not split into an empty type — the String/EmptyString
// non-uniformity is text-only), and is indexed by byte offset. It is the
// payload type for `effect File` and `effect Net` I/O.
//
// Like `String` it is a `newtype` (opaque body, type-level size bound), built
// by a `BytesBuf<size>` (DEFERRED, see Buffer.ck / StringBuf.ck) that freezes
// into it.

mod Bytes

// `Bytes` compares and renders byte-wise; no `Ord` is promised yet (byte
// ordering vs. some domain order is not a settled question — sketched).
newtype Bytes<size: Size> composes Eq, Show

// --- to_string — the fallible decode --------------------------------------
//
// UTF-8 decode. Fails with a typed, RETURNED error (not a raise) on invalid
// UTF-8 — `or Utf8Err`, matched by the caller (errors.md · accountable
// failures are returned). Yields `String<size> or EmptyString` because the
// decoded text may be empty (an empty `Bytes` decodes to `EmptyString`) and
// because, on success, the byte bound is also the char-byte bound. `Bytes` is
// an opaque `newtype`, so the decode is `intrinsic` (Buffer.ck · "Operation
// surface", Memory.ck · "intrinsic"); the `intrinsic` traps E0301 today
// (trap.md) and ratchets away with the Memory floor's.
fn to_string<size: Size>(b: Bytes<size>) -> String<size> or EmptyString or Utf8Err {
  intrinsic
}

// --- Utf8Err --------------------------------------------------------------
//
// An ordinary error value — there is no `Err<T>` wrapper and no `Exception`
// family (Error.ck). It carries a field (`at`), so it is a `record … composes
// Error` (like `AssertViolation`/`SourceLoc`); `data` bodies hold variants,
// not fields. The byte offset of the first invalid sequence and a
// human-readable explanation ride the inherited `Error` fields (`hint`,
// `site`, …); `at` pins the offset for machine consumption.
record Utf8Err composes Error {
  at: usize,
}
