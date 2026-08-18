// lists — the P2.4 gating fixture: list-literal construction + index-read,
// executed end-to-end under `ckc test`.
//
// A bootstrap list is a GROWABLE arena-backed interim (docs/impl/memory-model/arenas.md):
// the run path is resolve-only, so there is no static `N` to size a `List<T, N>`
// slot yet. The element buffer is allocated in the actor arena via `ck_rt_alloc`
// and reclaimed WHOLESALE with the arena — no header, no GC, no per-object free.
// The element STRIDE is the element type's width (the same static-frame law as a
// record field: Int 8, String 16, variant 8, record = sum-of-fields), so the
// elements sit contiguously and `xs[i]` loads at `buffer + i * stride`.
//
//   - construction `[10, 20, 30]` allocates `3 * 8` bytes and stores each Int;
//   - index-read `[10, 20, 30][2]` loads the third element (`30`);
//   - a list of records, indexed then field-projected (`[Point { x, y }][0].y`),
//     reads the indexed record element's field back out.
//
// `Assert::equal(a, b, hint)` desugars to `check(a == b, hint)`, a NON-FATAL meta
// observation (P2.1). `actor Main` is the corpus convention; `ckc test` runs the
// `test fn`s, not the actor.

mod Main

actor Main {
  fn spawn() {}
  test {}
}

record Point {
  x: Int,
  y: Int,
}

// Two Int index-reads at offsets 0 and 2 * stride.
test fn list_indexes() effect Assert {
  Assert::equal([10, 20, 30][0], 10, "index 0 is 10");
  Assert::equal([10, 20, 30][2], 30, "index 2 is 30");
}

// A list of records: index the element, then project its `y` field back — the
// greeter path (`xs[0].field`) the later slices lean on.
test fn list_of_records_projects() effect Assert {
  Assert::equal([Point { x: 1, y: 2 }][0].y, 2, "indexed record field y is 2");
}
