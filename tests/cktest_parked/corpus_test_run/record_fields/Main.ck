// record_fields — the P2.2 gating fixture: record construction + field
// projection, executed end-to-end under `ckc test`.
//
// A record is STATIC FRAME LAYOUT (docs/impl/memory-model/arenas.md): a fixed
// slot whose size is the SUM of its fields' sizes, each field at a
// compile-time-known offset — no header, no GC, no per-object free. Construction
// `R { f: v }` writes each field into that slot; projection `r.f` reads the value
// back from the field's offset. These `test fn`s build a record INLINE (no `let`
// — bindings are R2) and assert a projected field, proving both directions run:
//
//   - `point_projects_fields`       — a two-`Int`-field record; both fields read
//                                     back at their offsets (`.x` at 0, `.y` at 8).
//   - `string_field_shifts_offsets` — a record whose middle field is a `String`
//                                     (the `(ptr, len)` pair, 16 bytes); the
//                                     trailing `Int` reads back at the offset the
//                                     String field pushed it to, proving String
//                                     fields embed correctly in the layout.
//
// `Assert::equal(a, b, hint)` is a NON-FATAL meta observation (P2.1); `Int` `==`
// lowers to `icmp eq`. `String`-field EQUALITY is P2.5, so only `Int` fields are
// asserted here (the String field is proven via the offset it forces).
//
// `actor Main` is the corpus convention (every app has a Main); `ckc test` runs
// the `test fn`s, not the actor.

mod Main

actor Main {
  fn spawn() {}
  test {}
}

record Point {
  x: Int,
  y: Int,
}

record Tagged {
  id:    Int,
  label: String,
  rank:  Int,
}

// Two `Int` fields read back at their own offsets. `;` terminates every
// statement (docs/syntax.md); newlines are trivia.
test fn point_projects_fields() effect Assert {
  Assert::equal(Point { x: 3, y: 4 }.x, 3, "x field is 3");
  Assert::equal(Point { x: 3, y: 4 }.y, 4, "y field is 4");
}

// A `String` field (16 bytes) sits between two `Int`s; the trailing `Int` reads
// back at the offset the String field pushed it to — proving String-field layout.
test fn string_field_shifts_offsets() effect Assert {
  Assert::equal(Tagged { id: 9, label: "hi"::String, rank: 42 }.rank, 42, "rank after a string field is 42");
}
