// Assert — impl: the soft-assert observation sink in CkLang (FS-test), what
// `ck_rt_assert_check` does in Rust today: emit one `AssertEvaluated` with
// the REAL evaluated boolean, predicate text, hint, and call site — and, on
// failure, poison the running test (set its failed flag) and record one
// wire-encoded `FailedAssert` entry for its `TestFailed` record. Execution
// ALWAYS continues — an assert is a NON-FATAL meta observation
// (decisions-assert-model.md · [[assert-as-meta-observation]]): soft-assert
// RETURNS, never raises, never aborts the body.
//
// HOW A CALL GETS HERE. `Assert::check` / `Assert::equal` in a test body are
// the AMBIENT builtin ops — codegen's assert tier still evaluates the
// predicate (`icmp` / the String byte compare) and materializes the
// predicate's source text, the hint, and the site span; on the freestanding
// test path it then calls THIS module's `soft_check` instead of the
// `ck_rt_assert_check` leaf (the `Alloc` → `Call(Arena::alloc)` retarget
// precedent — the injected call bypasses source resolution). `soft_check`
// therefore takes the evaluated boolean as an `Int` word (0/1) and the site
// span as three `Int` words: the compiled caller's ABI, stated manifestly.
// This module deliberately does NOT declare fns named `check`/`equal`/
// `guard` — a module item would shadow the same-named ambient op (module
// items win path narrowing before the effect fallthrough).
//
// The per-test state (failed flag, entry cursor/count, the two regions) is
// reached through `Test.ck`'s test cell (`Test::head()` / `Test::entries()`
// — see Test.ck's region layout law). A failed entry is laid down in the
// entries region in ck_rt::wire's exact `FailedAssert` encoding:
//
//   [c] kind u8 (0 Soft — the zero-filled/spill byte, never stored)
//   [c+1..c+5) pred_len u32 · [c+5..c+5+p) predicate bytes
//   [c+5+p] hint present u8 (1) · [c+6+p..c+10+p) hint_len u32
//   [c+10+p..c+10+p+h) hint bytes · then site file/start/end u32×3
//   entry size 22+p+h
//
// The word-store framing law (Meta.ck's header) holds at runtime offsets
// too: offsets strictly increase, each store's zero high-bytes are
// overwritten by the next field, and the final store's 4-byte spill lands in
// the next entry's kind byte (0) — overwritten again by that entry's first
// store if one follows, shipped as the correct zero if not.

mod Assert

// The retargeted soft-assert sink (see the header): observe, and on failure
// poison the running test + record the entry.
fn soft_check(passed: Int, text: String, hint: String, site_file: Int, site_start: Int, site_end: Int) -> Unit {
  let head = Test::head();
  let actor_id = Floor::load::<Int>(Floor::address_at(head, 4056::usize));
  Meta::assert_evaluated(actor_id, passed, text, hint, site_file, site_start, site_end);
  outcome(head, passed, text, hint, site_file, site_start, site_end);
}

// Route the outcome: a held predicate is done (the observation was emitted);
// a failed one records. Returns a dummy `0` (the bootstrap's value-position
// `match` shape — the caller discards it).
fn outcome(head: Region, passed: Int, text: String, hint: String, site_file: Int, site_start: Int, site_end: Int) -> Int {
  match passed == 0 {
    true  -> note_failure(head, text, hint, site_file, site_start, site_end)
    false -> 0
  }
}

// The failure path: set the test's failed flag, append one wire-encoded
// `FailedAssert` entry at the entries cursor, and advance cursor + count.
// Soft semantics — this RETURNS; the test body continues.
fn note_failure(head: Region, text: String, hint: String, site_file: Int, site_start: Int, site_end: Int) -> Int {
  Floor::store::<Int>(Floor::address_at(head, 4064::usize), 1);
  let entry_region = Test::entries();
  let cursor = Floor::load::<Int>(Floor::address_at(head, 4072::usize));
  let p = Meta::str_len(text);
  let h = Meta::str_len(hint);
  Floor::store::<Int>(Floor::address_at(entry_region, cursor::usize + 1::usize), p);
  Meta::append_str(entry_region, cursor + 5, text);
  Floor::store::<Int>(Floor::address_at(entry_region, (cursor::usize + 5::usize) + p::usize), 1);
  Floor::store::<Int>(Floor::address_at(entry_region, (cursor::usize + 6::usize) + p::usize), h);
  Meta::append_str(entry_region, (cursor + 10) + p, hint);
  Floor::store::<Int>(Floor::address_at(entry_region, ((cursor::usize + 10::usize) + p::usize) + h::usize), site_file);
  Floor::store::<Int>(Floor::address_at(entry_region, ((cursor::usize + 14::usize) + p::usize) + h::usize), site_start);
  Floor::store::<Int>(Floor::address_at(entry_region, ((cursor::usize + 18::usize) + p::usize) + h::usize), site_end);
  Floor::store::<Int>(Floor::address_at(head, 4072::usize), ((cursor + 22) + p) + h);
  let count = Floor::load::<Int>(Floor::address_at(head, 4088::usize));
  Floor::store::<Int>(Floor::address_at(head, 4088::usize), count + 1);
  0
}
