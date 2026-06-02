// String — text, one layer up from the floor. Canonical spec:
// docs/stdlib/type_strings.md, docs/types.md (the `newtype` example).
//
// This is the worked answer to the opening question. `String` is a
// `newtype`, NOT `type String = Buffer<Char, size>`:
//
//   - `type` is alias-only — it makes no new identity. An alias would make
//     `String` freely interchangeable with its right-hand side; we want a
//     distinct, opaque type.
//   - `newtype` is the "opaque-bodied primitive with type-level params"
//     keyword (types.md). Its body — a UTF-8 byte store — is the runtime's
//     concern; the user never spells or sees it. That opacity is the point.
//   - The body is UTF-8 BYTES, not a `Char` array (a `Char` is a 4-byte
//     scalar; UTF-8 packs 1–4 bytes). So even the builder under it
//     (StringBuf.ck) is not `Buffer<Char>`.
//   - `Buffer`/`StringBuf` are the mutable BUILDERS; `String` is the
//     immutable FROZEN value. `String` is what `StringBuf::freeze` yields,
//     not a buffer aliased.
//
// So the tower is:  u8/Char (floor) -> StringBuf (build) -> String (frozen).

mod String

// --- String<size> — structurally non-empty UTF-8 text ---------------------
//
// A value of type `String` has AT LEAST ONE character (type_strings.md ·
// "structurally non-empty"). The empty case is its own type, `EmptyString`
// (below). `size` is the max BYTE length. `String` is a value type, so it
// composes the value traits — compare/order/render/hash the frozen text
// (auto-derived, traits.md · "Auto-derive rules").
newtype String<size: Size> composes Eq, Ord, Show, Hash

// --- EmptyString — the empty case, intrinsic ------------------------------
//
// `EmptyString` has a single inhabitant, also written `""`. The lexer types
// `""` as `EmptyString` and any non-empty literal as `String` (it is
// compiler-provided, like the floor scalars — not declared here). It is
// named only so this module's prose can refer to it. "Maybe empty" is the
// explicit union `String<size> or EmptyString`, which makes the empty case
// visible in every signature where it matters (e.g. `Panic::raise`'s `hint`
// is `String`, NOT `String or EmptyString` — every raise carries a non-empty
// explanation).

// --- Concatenation: `+` (builtin operator) --------------------------------
//
// `+` over text is a one-shot immutable combine (O(total), allocates a fresh
// value — `Alloc<Ctx>` compiler-attached). It is the floor operator, not a
// method here; the result narrows across the empty split:
//
//   String      + String      -> String
//   String      + EmptyString -> String
//   EmptyString + String      -> String
//   EmptyString + EmptyString -> EmptyString
//
// To accumulate an UNKNOWN number of pieces in a loop, reach for StringBuf
// and `freeze` once — `+` in a loop is O(n²) and the language refuses to
// hide that (Buffer.ck · "Why explicit").

// --- bytes() — encode to Bytes --------------------------------------------
//
// UTF-8 encode. The byte length is bounded by the same `size`, so the result
// is `Bytes<size>` (Bytes.ck). `Bytes::to_string` is the fallible inverse.
// `String` is an opaque `newtype` over a UTF-8 byte store, so the encode is
// `intrinsic` (Memory.ck · "intrinsic"); the `intrinsic` traps E0301 today
// (trap.md) and ratchets away with the Memory floor's.
fn bytes<size: Size>(s: String<size>) -> Bytes<size> {
  intrinsic
}

// --- slice — PENDING (the span fork) --------------------------------------
//
// Slicing is the one piece deliberately NOT locked, because it depends on
// the span decision (memory-model · buffers-and-spans.md · "The fork for
// String / List"). Two candidate surfaces, NEITHER declared until you pick:
//
//   owned-copy:  fn slice(s, a, b) -> String<size> or EmptyString
//                  allocates a fresh string; simple, but churns the arena in
//                  a hot parse loop (cf. the route/ corpus parser).
//   span (view): fn slice(s, a, b) -> StrSpan
//                  zero-copy borrow, stack-only (a C#-`ref struct`-style view
//                  that cannot be stored, sent, captured, or returned past
//                  the owner's frame), `freeze`/copy to persist.
//
// Likely BOTH: a borrowing `slice` for parse-and-discard, plus an explicit
// "materialise this span to an owned String" when it must escape. Indexing
// by CHAR position is intentionally never offered (covert O(n) cost —
// type_strings.md); a span indexes by byte offset, like Bytes.
//
// This is the decision blocking the rest of the String operation surface
// (length, find, split, trim, …). Flagged for the review pass.
