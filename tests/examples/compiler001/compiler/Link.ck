// Link — the one question no single file can answer: is every name the
// program reads bound somewhere in it?
//
// At most twenty-six letters: a bound the alphabet sets, not the input, so
// `Names` is ordinary state with a number on it. Only the IR is on the heap.
//
// Both lists are filled by appending at `len` and read only below it. No
// slot is read before something wrote it.

mod Link

/// Refuse a program that reads a letter nothing binds. Raises `Unbound`.
fn check(names: Names) effect Panic -> Unit {
  let mut i: Int = 0;
  while<compiler::Mini::LETTERS> i < (names.read.len())::Int {
    if !Searchable::contains(names.read[i], names.bound) {
      Panic::raise(compiler::Mini::Refusal::Unbound,
        "the program reads a name that no `let` in any file binds; nothing is written for a program that does not link");
    }
    i with mut i + 1;
  }
}

/// Append at `len`, the one lawful place past the written slots.
fn note(letters: List<Int>, letter: Int) -> Unit {
  if !Searchable::contains(letter, letters) {
    letters[(letters.len())::Int] with mut letter;
  }
}
