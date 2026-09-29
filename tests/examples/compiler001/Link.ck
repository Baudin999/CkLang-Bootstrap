// Link — the one question no single file can answer: is every name the
// program reads bound somewhere in it?
//
// Twenty-six letters is a bound the alphabet sets, not the input, so `Names`
// is ordinary state with a number on it. Only the IR is on the heap.

mod Link

/// Refuse a program that reads a letter nothing binds. Raises `Unbound`.
fn check(names: Names) -> Unit effect Panic {
  let mut letter: Int = 0;
  while<Mini::LETTERS> letter < (Mini::LETTERS)::Int {
    if names.read[letter] && !names.bound[letter] {
      Panic::raise(Mini::Refusal::Unbound,
        "the program reads a name that no `let` in any file binds; nothing is written for a program that does not link");
    }
    letter with mut letter + 1;
  }
}
