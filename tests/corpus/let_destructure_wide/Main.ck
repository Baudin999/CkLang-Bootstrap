// let_destructure_wide — the R2c-cg offset-correctness vehicle (stdlib.md §9.5).
// A freestanding `-> Int` `fn main` destructures a record whose FIRST field is a
// wide `String` (two words, `(ptr, len)`), then sums the two `Int` fields that
// follow it. `let Tagged { label, lo, hi } = Tagged { label: "hi"::<String>, lo: 40, hi: 2 }`
// binds `lo`/`hi` at the offsets PAST the 16-byte `String` slot (16 and 24, not 0
// and 8); the tail `lo + hi` reads them back. `exit == 42` proves the field
// projection computes offsets correctly past a wide leading field — a mis-offset
// would read the `String` `ptr`/`len` words and never total 42. `label` is bound
// (the `(ptr, len)` pair) but unused here; the point is the offset arithmetic.
//
// No calls, so the body is vacuously freestanding. Gated by
// `ck_driver/tests/let_destructure_run.rs`.

mod Main

record Tagged { label: String, lo: Int, hi: Int }

fn main() -> Int {
  let Tagged { label, lo, hi } = Tagged { label: "hi"::<String>, lo: 40, hi: 2 };
  lo + hi
}
