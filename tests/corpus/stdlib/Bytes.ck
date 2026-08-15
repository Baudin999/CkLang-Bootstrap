// Bytes — impl: byte operations in PURE CkLang (MA1.5, plan row 14a item
// (4)). Public surface + prose in Bytes.ckh. Every line here is CkLang over
// the registered floor ISA — `Floor::{load,store}::<u8>` + `Floor::address_at` (MA1.4's
// byte width) driven by a `while<N>` loop (MA1.2) — plus the three String
// selectors below, now PURE CkLang over the newtype convention (`s.value` rep
// read + `String((| .. |))` construction), no `= intrinsic` left. This unit is
// WHY the row's primitives exist: the `Meta.ck` wire framing copies its record
// text through `copy`, retiring the pass's `append_str`/`str_len` special forms.
//
// LOOP SHAPE (the honest bootstrap): a runtime-`len` copy cannot ride `for`
// (range endpoints must be literals — the MA1.2b scope), so `copy` is a
// `while<65536>` over a memory-held cursor (no `let mut` exists; the counter
// lives in a scratch region acquired and released per call — two syscalls,
// correct-first bootstrap cost). The 65536 ceiling is the bounded-everything
// choice — one arena region's capacity, the largest copy the floor can need;
// a longer copy EXCEEDS the declared bound and raises
// `IterationBound::Exceeded` (MA1.2's enforced-bound rule), never spins.

mod Bytes

// Copy `len` bytes from the start of `src` to `dst` starting at byte `at` —
// one byte per iteration through the `::<u8>` width (a type-accurate genuine
// `I8` load/store — one byte moves, neighbors untouched). Bytes past `len`
// never move.
fn copy(src: Region, dst: Region, at: Int, len: Int) -> Unit {
  let cursor = Alloc::os_acquire(64::usize);
  while<65536> Floor::load::<Int>(Floor::address_at(cursor, 0::usize)) < len {
    let i = Floor::load::<Int>(Floor::address_at(cursor, 0::usize));
    let b = Floor::load::<u8>(Floor::address_at(src, i::usize));
    Floor::store::<u8>(Floor::address_at(dst, at::usize + i::usize), b);
    Floor::store::<Int>(Floor::address_at(cursor, 0::usize), i + 1);
  }
  Alloc::os_release(cursor);
}

// Read the one byte at offset `i` of `r` — the byte-access surface the
// self-hosted lexer walks a source region through.
fn at(r: Region, i: Int) -> u8 = Floor::load::<u8>(Floor::address_at(r, i::usize))

// Write the one byte `b` at offset `i` of `r` — the mirror of `at`, the
// byte-store surface the self-hosted emitter builds its image through.
fn put(r: Region, i: Int, b: u8) -> Unit = Floor::store::<u8>(Floor::address_at(r, i::usize), b)

// The String value's content base as a readable region — PURE CkLang over the
// newtype convention (`Types.ck`, TWO CONVENTIONS). `s.value` reads the String's
// rep — the named tuple `(| position: usize, len: usize |)` — and its two words
// ARE the region's `(offset, size)`. No `= intrinsic`, no word-selector leaf:
// the generic rep-read law reads a String's own record, exactly as any newtype.
fn of_str(s: String) -> Region = Region { offset: s.value.position, size: s.value.len }

// The String value's byte length — the `len` word of its rep, read via the
// generic `s.value` newtype rep-read and coerced to `Int` (the ≤1-instruction
// coercion law). No leaf, no special form: an ordinary record projection.
fn str_len(s: String) -> Int = s.value.len::Int

// Build a String value from a content region `r` and a byte length `len` — the
// INVERSE of `of_str`/`str_len`, PURE CkLang over the newtype construction
// `N(r)` (`Types.ck`, TWO CONVENTIONS): `String((| position, len |))` re-presents
// the `(ptr, len)` rep words in the String's own value representation. No
// constructor intrinsic — the generic newtype-ctor law builds the String,
// letting `Concat` return its freshly-copied result String in pure CkLang.
fn as_str(r: Region, len: Int) -> String = String((| r.offset, len::usize |))

// Compare `len` bytes of `a` and `b` for equality, in PURE CkLang — the byte
// engine `Equals<String>` (Prelude) bottoms out in. A `while<65536>` over a
// memory-held cursor (the `copy` shape, no `let mut`): the scratch word 0 is the
// cursor, word 8 the running "equal so far" `Bool`. The loop stops at the FIRST
// mismatch (the `&& equal` guard), so the final flag is that byte's `a == b`
// verdict — `false`. Bounded at 65536 like `copy`; a longer `len` raises
// `IterationBound::Exceeded`, never spins.
fn byte_eq(a: Region, b: Region, len: Int) -> Bool {
  let scratch = Alloc::os_acquire(64::usize);
  Floor::store::<Int>(Floor::address_at(scratch, 0::usize), 0);
  Floor::store::<Bool>(Floor::address_at(scratch, 8::usize), true);
  while<65536> Floor::load::<Int>(Floor::address_at(scratch, 0::usize)) < len && Floor::load::<Bool>(Floor::address_at(scratch, 8::usize)) {
    let i = Floor::load::<Int>(Floor::address_at(scratch, 0::usize));
    let ba = Floor::load::<u8>(Floor::address_at(a, i::usize));
    let bb = Floor::load::<u8>(Floor::address_at(b, i::usize));
    Floor::store::<Bool>(Floor::address_at(scratch, 8::usize), ba == bb);
    Floor::store::<Int>(Floor::address_at(scratch, 0::usize), i + 1);
  }
  let result = Floor::load::<Bool>(Floor::address_at(scratch, 8::usize));
  Alloc::os_release(scratch);
  result
}
