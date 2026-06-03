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

// A `record` over the Memory floor, the StringBuf twin of Buffer.ck (same
// reasoning: ops writable in CkLang ⇒ `record`, not opaque `newtype`; opacity
// rides on field privacy). `region` is the UTF-8 byte store; `len` is the
// BYTES written so far (char count is NOT tracked while building). The
// type-level `size: Size` is the max BYTE length and, being a named lowercase
// param, is itself the immutable `buf.size` field (five-keyword carve-up). It
// is deliberately NOT `Buffer<Char, size>`: text is UTF-8 bytes (1–4 per
// char), so the store is `u8`s, not a `Char` array.
record StringBuf<size: Size> {
  region: Region,
  len:    usize,
}

// --- Operation surface (CkLang over the Memory floor) ---------------------
//
// `new` is the only static; `with_capacity` folds away (the type-level `size`
// IS the byte capacity, reserved exactly up front). `push` appends one char's
// 1–4 UTF-8 bytes and bumps `len`; `push_str` forwards each char of a
// maybe-empty string (an empty piece contributes nothing). `len` is the byte
// count. Every mutating op writes in place with `with mut` (the binding is
// `uniq`) and returns `Unit`; only `freeze` consumes.
//
// `freeze` yields `String<size> or EmptyString` — NOT bare `String` — because
// a buffer that received no pushes built nothing, and the empty case is its
// own type (String.ck). This shape difference from `Buffer::freeze` (a plain
// `List<T, size>` including `[]`) is the String/List empty-handling asymmetry,
// surfaced exactly at the freeze.

fn new<size: Size>() -> StringBuf<size> {
  StringBuf {
    region: Memory::os_acquire(size),
    len:    0,
  }
}

// `push` encodes `c` to UTF-8 at the cursor and advances `len` by the bytes
// written. Past the bound it is the catastrophic OOM path (Panic::raise — R11
// upcall). The bound check guards at least one byte of headroom; the exact
// 1–4-byte boundary is a refinement (the encode reports its own width `n`).
fn push<size: Size>(buf: StringBuf<size>, c: Char) -> Unit {
  match buf.len < buf.size {
    false -> Panic::raise(OutOfMemory {}, "string buffer filled past its bound")
    true  -> {
      let at = Memory::handle_at::<u8>(buf.region, buf.len);
      let n  = encode_utf8(at, c);
      buf with mut { len: buf.len + n }
    }
  }
}

// `push_str` forwards each char of `s`, reusing `push` (so the bound check
// rides along). Iterating an `EmptyString` yields nothing, so an empty piece
// contributes nothing — exactly why the param is `String<size> or
// EmptyString` and not bare `String`.
fn push_str<size: Size>(buf: StringBuf<size>, s: String<size> or EmptyString) -> Unit {
  for c in s {
    buf.push(c);
  }
}

// `len` reads the live byte count.
fn len<size: Size>(buf: StringBuf<size>) -> usize {
  buf.len
}

// `clear` rewinds to zero bytes, keeping the region for reuse.
fn clear<size: Size>(buf: StringBuf<size>) -> Unit {
  buf with mut { len: 0 }
}

// `freeze` is the `uniq -> imm` transition: it consumes `buf` and hands its
// region to a fresh immutable `String<size> or EmptyString` (EmptyString when
// `len == 0`). Like `Buffer::freeze` it stays `intrinsic` until `String` lands
// as a CkLang `record` over the floor (String.ck), then reduces to a record
// move guarded by `len`.
fn freeze<size: Size>(buf: StringBuf<size>) -> String<size> or EmptyString {
  intrinsic
}

// The one irreducible primitive: write `c`'s 1–4 UTF-8 bytes at `at` and
// return the byte count. UTF-8 encoding is mask/shift bit math, and CkLang has
// no bitwise operators yet, so it is below CkLang — the text analog of
// Memory's `store`. `intrinsic` FOR NOW: it reduces to ordinary CkLang the day
// bitwise operators land (a separate, unproposed decision).
fn encode_utf8(at: Handle<u8>, c: Char) -> usize {
  intrinsic
}

// --- BytesBuf — DEFERRED --------------------------------------------------
//
// `BytesBuf<size>` is the same builder for `Bytes` (String.ck), freezing to
// an immutable `Bytes`. It follows this contract exactly and lands with the
// rest of `Bytes` (type_buffer.md · "What is pending").
