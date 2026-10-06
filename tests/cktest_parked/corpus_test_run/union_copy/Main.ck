// union_copy — the MA2a stone (plan row 14b's first half): a payload-union
// value crosses a CALL boundary BY COPY, both directions — the LC5 scope-out
// closed. Messages ARE payload variants, so nothing sends until this lowers;
// this is send-is-serialize's semantic precursor.
//
//   caller:  Maybe::Some(40)  — a 16-byte tagged-record frame (tag + slot)
//   arg ↓    the call site copies the frame word-for-word into a FRESH
//            caller-side frame and passes the COPY's base: the callee owns
//            its copy, never an alias of the caller's frame;
//   callee:  matches its copy (tag compare + slot load), constructs
//            Maybe::Some(x + 2) in its OWN frame;
//   ret ↑    the return site copies the callee frame into the ARENA — the
//            caller-outliving space a String concat result already rides
//            (the callee's stack frame dies at return; returning its
//            pointer would dangle) — and returns the arena base;
//   caller:  matches the returned value → 42, the process exit code.
//
// Still honestly OUT (the remaining LC5 scope-outs, each a real spanned
// `LowerError::PayloadValue`): a mixed-union value as an effect-OP argument
// (`Assert::equal` would word-compare the frame pointer), in a record field
// or list element (would alias the frame), under `==` (`equals_struct` is a
// later stone), and as a nested variant payload.
// Gated by `ck_driver/tests/union_copy_run.rs`.

mod Main

data Maybe { Some(Int), None }

fn bump(m: Maybe) -> Maybe {
  match m {
    Maybe::Some(x) -> Maybe::Some(x + 2)
    Maybe::None -> Maybe::None
  }
}

fn main() -> Int {
  let out = bump(Maybe::Some(40));
  match out {
    Maybe::Some(x) -> x
    Maybe::None -> 0
  }
}
