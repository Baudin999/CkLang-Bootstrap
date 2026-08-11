// arena_return — the Alloc **Arena** stone: the 3-word `Arena` record now
// crosses a `fn` boundary BY VALUE, brought alive by the return-area convention
// (this slice). An `Arena` is `{ region: Region, cursor: usize }` — a `Region`
// is `(offset, size)` — so its flattened return is three words, one wider than
// the SysV register-return budget (rax:rdx). Before this slice
// `Alloc::arena_over` / `Alloc::reset` were dead code: their 3-word returns
// could not fit two registers. Now they ride back through a caller-allocated
// return area (the callee stores the three words through a hidden leading
// pointer; the caller binds the same frame as the returned `Arena`). Selection
// is on the 3-word SHAPE, never a type name.
//
// The flow (`Alloc.ck`): acquire ONE OS region, carve a sub-region, `arena_over`
// it (3-word `Arena` return #1), `reset` it (3-word `Arena` return #2, the
// "pop": cursor → 0), then write two distinct words at the arena's base and one
// bump-step on — addressed through the arena's own `(region, cursor)` fields,
// projected off the value the return area delivered — and read both back.
// 11 + 31 = 42 only if BOTH 3-word `Arena` returns crossed intact (a dropped
// `region.offset` base reads garbage) AND reset rewound the cursor to 0.
//
// `Alloc::alloc` (a named-tuple `(| handle, arena |)` return) is exercised by
// its OWN stone (`alloc_named_tuple`) since the named-tuple projection slice
// (debt #38) landed: a named tuple's labelled fields now project by name through
// the one record-layout law, and the record-field-word bug below is fixed
// (debt #63), so `Arena { region: r, .. }` from a variable now carries the
// region's `size` word. This stone keeps its ORIGINAL shape — `arena_over` /
// `reset` (the 3-word `Arena` return-area ABI it was written to gate) — and
// still writes through the RESET arena, a deliberate exercise of the reset path;
// the record-copy caveat it once sidestepped no longer applies (both `region`
// words survive), so `address_at`'s `region.offset` + `cursor` reads stay honest
// for the reason they always were, not to dodge a dropped word.
//
// Concrete `Floor::store`/`load::<Int>` through `Alloc::address` (never the
// generic `Alloc::read`/`write`, which await the cross-module generic-stamps
// fix), exactly as `alloc_roundtrip` does.
//
// Gated by `ck_driver/tests/arena_return_run.rs` (asserts freestanding).

mod Main

fn main() -> Int {
  let region = Alloc::os_acquire(65536::usize);
  let sub = Alloc::slice(region, 4096::usize, 4096::usize);

  // arena_over returns the 3-word `Arena` BY VALUE through the return area;
  // reset returns it again (cursor rewound to 0 — the "pop").
  let arena0 = Alloc::arena_over(sub);
  let arena1 = Alloc::reset(arena0);

  // Write two distinct words at the base and one bump-step on, addressed through
  // the arena's own (region, cursor) — the fields projected off the 3-word value
  // the return area delivered.
  Floor::store::<Int>(Alloc::address(arena1.region, arena1.cursor), 11);
  Floor::store::<Int>(Alloc::address(arena1.region, arena1.cursor + 8::usize), 31);

  let a = Floor::load::<Int>(Alloc::address(arena1.region, arena1.cursor));
  let b = Floor::load::<Int>(Alloc::address(arena1.region, arena1.cursor + 8::usize));

  Alloc::os_release(region);

  match arena1.cursor == 0::usize {
    true -> a + b
    false -> 7
  }
}
