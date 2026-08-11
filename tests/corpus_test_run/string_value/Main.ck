// string_value — the newtype-convention run stone (`Types.ck`, TWO CONVENTIONS).
//
// A `newtype` exposes exactly two synthetic surfaces, and this fixture drives
// BOTH end to end, freestanding, over a real `String`:
//
//   - the REP READ `v.value` — on any newtype, `v.value` reads its
//     representation `R`; for a `String` that is the named tuple
//     `(| position: usize, len: usize |)`, so `s.value.len` / `s.value.position`
//     chain through named-tuple projection;
//   - the CONSTRUCTION `N(r)` — `String((| pos, len |))` builds a `String` value
//     from its rep words, the surface twin of the rep read.
//
// A `String` value is held as two FLAT register words `(position, len)` (`Str`),
// while a named tuple is a base-pointer frame — so the two surfaces bridge those
// representations GENERICALLY (keyed on the rep's word layout, never the name
// `String` / `value`): the rep read materializes the flat words into a frame the
// projection loads out of; construction materializes the rep frame and loads the
// newtype's native flat words back. Both directions must agree for a round trip.
//
// The flow, exercising every read so a dropped / mis-offset word flips the exit:
//   (1) read `.value.len` off a REAL `String` literal ("hello" → len 5) — the
//       flat→frame rep read on a genuine two-word String value;
//   (2)+(3) construct `String((| 3, 34 |))` from two raw words and ROUND-TRIP —
//       read BOTH `.value.position` (3) and `.value.len` (34) back out.
// Exit 42 iff 3 (round-tripped position) + 34 (round-tripped len) + 5 (literal
// len) all survived; a swapped offset or a dropped word flips the exit to a
// distinct diagnosable code.
//
// Gated by `ck_driver/tests/string_value_run.rs` (asserts freestanding).

mod Main

fn main() -> Int {
  // (1) The rep read over a REAL String literal: `position` is a runtime
  // pointer (unpredictable), but `len` is the byte count of "hello" (5).
  let hello: String = "hello";
  let hlen = hello.value.len;

  // (2)+(3) Construction from two raw words, then the round-trip rep read of
  // BOTH components — every word here is one we chose, so both are checkable.
  let made: String = String((| 3::usize, 34::usize |));
  let mpos = made.value.position;
  let mlen = made.value.len;

  // Exit 42 iff every read survived (3 + 34 + 5), each guard a distinct fail
  // code so a mis-projection is diagnosable from the exit alone.
  match mpos == 3::usize {
    true -> match mlen == 34::usize {
      true -> match hlen == 5::usize {
        true -> 42
        false -> 13
      }
      false -> 12
    }
    false -> 11
  }
}
