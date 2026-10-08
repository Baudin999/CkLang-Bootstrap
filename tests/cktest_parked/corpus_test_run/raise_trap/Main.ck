// raise_trap — the LC10 raise/trap stone: a `Panic::raise` breaks the running
// stack, runs the raising frame's `defer` on the way out (the propagation
// path), and is intercepted by the `trap` installed in the calling stack; the
// handler converts the raise to a value (decisions-error-and-type-model.md §0).
//
// `risky` stores 7, registers a defer that stores 42, then raises. The defer
// runs during propagation (7 → 42); the raise leaves `risky` past its normal
// return and lands in `run`'s `trap(e: BoomErr)`, whose handler reads the
// cell back — 42 iff the defer ran on the raise path. The handler's value is
// the block's value at the end of the trap's lexical scope (no resumption):
// the exit code. Exit 7 would mean the defer was skipped; exit 0 would mean
// the raise never left `risky` or the trap never fired.
//
// The read is the handler's trailing expression. `return` is NOT the spelling
// here: it parses (`docs/syntax.md` §Statements) but the v0 pass lowers every
// `StmtKind::Return` to `Unsupported` — and a literal `return 42` would exit
// 42 whether or not the defer ever ran, which is the one thing this app exists
// to discriminate.

mod Main

trait Error { hint: String }

data BoomErr composes Error {
  Oops
}

fn risky(r: Region) effect Panic -> Int {
  defer {
    Floor::store::<Int>(Floor::address_at(r, 0::u64), 42);
  };
  Floor::store::<Int>(Floor::address_at(r, 0::u64), 7);
  Panic::raise(BoomErr::Oops, "risky failed past its defer")
}

fn run(r: Region) effect Log -> Int {
  trap(e: BoomErr) {
    Log::info("trapped error");
    // The cell read is the handler's TAIL, not a discarded statement — the
    // handler's value is what the merge at the end of the trap's lexical
    // scope carries, and here that value IS the assertion (42 iff the defer
    // ran on the raise path). A `;` here would discard the proof and leave
    // the handler valueless in a block whose tail is an `Int`.
    Floor::load::<Int>(Floor::address_at(r, 0::u64))
  }
  let x = risky(r);
  x
}

fn main() -> Int {
  run(Alloc::os_acquire(64::usize))
}
