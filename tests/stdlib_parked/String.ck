// String — impl: the `List<Char>` -> `String` direction of the character
// surface. Public surface, the bound argument and the UTF-8 argument are in
// String.ckh; read that first.
//
// EVERY LINE IS PURE CkLang over units that already exist. There is no new
// floor leaf, no `= intrinsic` and no pass special form here: `Show<Char>`
// (Prelude) encodes one codepoint, `Bytes::copy` moves its bytes, and
// `Bytes::as_str` pairs the finished buffer with its length. The construction
// route is the one `impl Concat<String<sa>, String<sb>, String<sa + sb>>`
// already runs on (Prelude.ck) with a per-character stride in place of a
// two-operand one.
//
// LOOP SHAPE is the register-law `let mut` cursor `Http.ck:52` already runs:
// two counters, one mutation per counter per turn, `mut i with i + 1`. The
// `while<8>` bound is the list's own bound, so the loop cannot outrun the
// parameter type; a longer live length raises `IterationBound::Exceeded`
// (MA1.2's enforced-bound rule) rather than dropping characters.
//
// WHAT THIS COSTS, stated rather than hidden: one `mmap` for the result, plus
// one per character inside `Prelude::utf8_text`. Nine syscalls for eight
// characters is the correct-first bootstrap price, and it is the same price
// `Show` already pays everywhere it is called. The result region is
// deliberately NOT released; it is the returned String's storage, exactly as
// in the `Concat` impl.
//
// THAT ONE ACQUIRE IS PINNED, not tolerated. Architectural rule M1 freezes
// every place a running program can ask for memory, and this unit's row is
// ("tests/corpus/stdlib/String.ck", 1) in `CONDEMNED_ALLOC_SITES`
// (src/rust/crates/ck_driver/tests/architecture/alloc.rs). A second acquire
// here turns that gate RED. The ruling that admitted the first one, the two
// alternatives that were measured and rejected, and the condition under which
// it retires are written at the ratchet-history entry for 2026-08-20 beside
// `CONDEMNED_ALLOC_SITES_COUNT` in the same file.

mod String

// Build a String from up to eight Chars. The empty list has no `String` to
// return, because `String` is structurally non-empty (`Types.ck:47`), so the
// return is the union and this match is what lifts each member: the `true` arm
// produces an `EmptyString`, the `false` arm a `String`, and each arm tags its
// own value. A body written as a bare `= expr` over a union return does NOT
// tag, so the match is load-bearing, not stylistic.
//
// The empty value is spelled `""` through an annotated `let` rather than
// `EmptyString((| 0, 0 |))`: the literal lowers to a real two-word rodata
// constant, so the returned descriptor points at something readable instead of
// at address 0.
fn from_chars(cs: List<Char, 8>) -> String or EmptyString {
  match cs.value.len == 0::usize {
    true  -> { let empty: EmptyString = ""; empty }
    false -> utf8_pack(cs)
  }
}

// The encoder. Acquire a result region sized for the WORST case (8 codepoints
// times 4 bytes), then walk the live characters, encoding each through
// `Show<Char>` and appending its bytes at the running offset. The final offset
// IS the byte length, which is why the result is exact even though the buffer
// is worst-cased: `Bytes::as_str` pairs the buffer with `at`, not with 32.
//
// `Show::show(cs[i])` is the whole UTF-8 correctness argument. It is
// `Prelude::utf8_text`, the encoder `Show<Char>` already dispatches to, so a
// codepoint above 127 arrives here as the 2, 3 or 4 bytes it actually is. The
// alternative, `Floor::ireduce::<i64, u8>(cs[i]::Int)`, is one instruction
// cheaper and silently mangles every non-ASCII character.
fn utf8_pack(cs: List<Char, 8>) -> String {
  let n = cs.value.len::Int;
  let dst = Alloc::os_acquire(32::usize);
  let mut i: Int = 0;
  let mut at: Int = 0;
  while<8> i < n {
    let text = Show::show(cs[i]);
    let width = Bytes::str_len(text);
    Bytes::copy(Bytes::of_str(text), dst, at, width);
    mut at with at + width;
    mut i with i + 1;
  }
  Bytes::as_str(dst, at)
}
