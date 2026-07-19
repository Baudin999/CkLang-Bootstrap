// record_field_words — the debt #63 SOUNDNESS stone: a record field whose
// initializer is a MULTI-WORD record read from a VARIABLE contributes ALL its
// words, by repr width — never one word per field.
//
// Before the fix, constructing `Box { span: s, tag: … }` from a 2-word record
// variable `s` (a `{ lo, hi }`) kept only `s.lo` and DROPPED `s.hi`: the layout
// classified the record-bound local (a 1-word frame-base pointer) as a single
// `Int` word, so the frame was under-sized and the adjacent field clobbered the
// dropped word. A program reading back `.span.hi` got garbage. The fix
// classifies a record-/tuple-typed local from its recorded TYPE (the full-width
// `ValueRepr::Record`), so every word of the field survives.
//
// The stone is discriminating across the whole bug surface: the 2-word `Span`
// field is built from a variable (`span: s`), the `Box` crosses a `fn` boundary
// BY VALUE both ways (arg flatten + the return-area repack — `Box` is 3 words),
// and BOTH span words plus the trailing scalar are read back and checked for
// EXACT equality. The words are distinct (lo=17, hi=19, tag=6) and each guard
// fails to its own exit code, so a dropped `hi`, a mis-based frame, or a
// clobbered word flips the exit off 42 — `hi` is the word the pre-fix path lost.
//
// Gated by `ck_driver/tests/record_field_words_run.rs` (asserts freestanding).

mod Main

record Span { lo: usize, hi: usize }        // a 2-word record
record Box  { span: Span, tag: usize }      // a 3-word record: a 2-word record field + a scalar

// The field `span: s` is a MULTI-WORD record read from a VARIABLE — the exact
// shape debt #63 dropped a word on. `tag` is the trailing scalar whose offset
// depends on `span` contributing BOTH its words.
fn wrap(s: Span) -> Box = Box { span: s, tag: 6::usize }

// Cross a `fn` boundary by value both ways: `Box` is 3 words, so the return
// rides the return area (the callee stores + repacks the flattened word list).
fn roundtrip(b: Box) -> Box = b

fn main() -> Int {
  let s = Span { lo: 17::usize, hi: 19::usize };   // two DISTINCT words
  let b0 = wrap(s);                                // Box { span: (17, 19), tag: 6 }
  let b1 = roundtrip(b0);                          // arg-flatten + return-area repack

  let lo  = b1.span.lo;                            // must be 17
  let hi  = b1.span.hi;                            // must be 19 — the word the bug DROPPED
  let tag = b1.tag;                                // must be 6 — its offset needs both span words

  // Exit 42 iff every word survived EXACTLY (17 + 19 + 6 = 42); a distinct
  // non-42 code per failed word so a regression names which word was lost.
  match lo == 17::usize {
    true -> match hi == 19::usize {
      true -> match tag == 6::usize {
        true  -> (lo::Int + hi::Int) + tag::Int
        false -> 3
      }
      false -> 2
    }
    false -> 1
  }
}
