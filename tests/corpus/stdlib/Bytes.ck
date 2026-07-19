// Bytes — impl: byte operations in PURE CkLang (MA1.5, plan row 14a item
// (4)). Public surface + prose in Bytes.ckh. Every line here is CkLang over
// the registered floor ISA — `Floor::{load,store}::<u8>` + `Floor::handle_at` (MA1.4's
// byte width) driven by a `while<N>` loop (MA1.2) — plus the two String
// ABI-word leaves below. This unit is WHY the row's primitives exist: the
// `Meta.ck` wire framing copies its record text through `copy`, retiring the
// pass's `append_str`/`str_len` special forms.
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
  while<65536> Floor::load::<Int>(Floor::handle_at(cursor, 0::usize)) < len {
    let i = Floor::load::<Int>(Floor::handle_at(cursor, 0::usize));
    let b = Floor::load::<u8>(Floor::handle_at(src, i::usize));
    Floor::store::<u8>(Floor::handle_at(dst, at::usize + i::usize), b);
    Floor::store::<Int>(Floor::handle_at(cursor, 0::usize), i + 1);
  }
  Alloc::os_release(cursor);
}

// The String value's content base — its POINTER word, retyped as a readable
// region. An ABI-word selection leaf (the `size_of` tier: no instruction at
// all — a String is the two-word `(ptr, len)` pair and this IS word 0);
// registered in the compiler's closed floor registry.
fn of_str(s: String) -> Region = intrinsic

// The String value's byte length — its LENGTH word (ABI word 1). The same
// selection tier as `of_str`; together they let surface CkLang walk a
// String's bytes without any hidden pass special form.
fn str_len(s: String) -> Int = intrinsic

// Build a String value from a content region `r` and a byte length `len` — the
// INVERSE of `of_str`/`str_len`: it selects `r`'s pointer ABI word and pairs it
// with `len` into the two-word `(ptr, len)` String value. An ABI-word selection
// leaf (the `size_of` tier — pure word composition, no instruction at all),
// registered in the compiler's closed floor registry alongside `of_str`.
//
// ORCHESTRATOR RULING (operators B2): `as_str` JOINS THE CONDEMNED String/Bytes
// word-selector family (`of_str`/`str_len`, plan.md slice 1). It is re-expressed
// as ordinary record construction when `String` becomes a real record (the
// slice-8 `Ty::String` collapse) — SAME owning slice, not new permanent surface.
// It exists now so `Concat` can build its result String in pure CkLang over the
// floor `copy` loop, retiring the last Rust-side concat lowering.
fn as_str(r: Region, len: Int) -> String = intrinsic

// Compare `len` bytes of `a` and `b` for equality, in PURE CkLang — the byte
// engine `Equals<String>` (Prelude) bottoms out in. A `while<65536>` over a
// memory-held cursor (the `copy` shape, no `let mut`): the scratch word 0 is the
// cursor, word 8 the running "equal so far" `Bool`. The loop stops at the FIRST
// mismatch (the `&& equal` guard), so the final flag is that byte's `a == b`
// verdict — `false`. Bounded at 65536 like `copy`; a longer `len` raises
// `IterationBound::Exceeded`, never spins.
fn byte_eq(a: Region, b: Region, len: Int) -> Bool {
  let scratch = Alloc::os_acquire(64::usize);
  Floor::store::<Int>(Floor::handle_at(scratch, 0::usize), 0);
  Floor::store::<Bool>(Floor::handle_at(scratch, 8::usize), true);
  while<65536> Floor::load::<Int>(Floor::handle_at(scratch, 0::usize)) < len && Floor::load::<Bool>(Floor::handle_at(scratch, 8::usize)) {
    let i = Floor::load::<Int>(Floor::handle_at(scratch, 0::usize));
    let ba = Floor::load::<u8>(Floor::handle_at(a, i::usize));
    let bb = Floor::load::<u8>(Floor::handle_at(b, i::usize));
    Floor::store::<Bool>(Floor::handle_at(scratch, 8::usize), ba == bb);
    Floor::store::<Int>(Floor::handle_at(scratch, 0::usize), i + 1);
  }
  let result = Floor::load::<Bool>(Floor::handle_at(scratch, 8::usize));
  Alloc::os_release(scratch);
  result
}
