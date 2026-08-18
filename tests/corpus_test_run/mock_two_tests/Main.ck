// mock_two_tests — the gate for SHARED test-object emission (P2.6).
//
// TWO `test fn`s each (a) call the SAME user fn `store`, which (b) calls the SAME
// mock op `Bag::record` that MUTATES a `List<Int>` state field. This is the
// greeter shape (two `Log` tests both calling `greet`, which calls `Log::info`,
// which appends to the mock's `entries` list). Before the fix each test emitted
// its own copy of the shared code + region, so two tests collided on one symbol:
//
//     codegen failed: cranelift backend error:
//     Duplicate definition of identifier: ck_user_fn_<id>   (shared `store`)
//     ... or ck_mock_state_<id>                              (shared region)
//
// Now the shared user fn, the shared mock op, and the effect's state region are
// each emitted ONCE for the whole test object; every test reuses them. Per
// `docs/effects.md` "state is fresh per test invocation", each test re-inits the
// region at its own (sequential) entry, so state is isolated. This fixture proves
// BOTH properties:
//
//   (1) shared-code / duplicate-symbol: two tests share `store` + `Bag::record` +
//       the `Bag` region and both run to PASS (the exact crash, now fixed);
//   (2) isolation / cleanup: each test stores a DISTINCT value and asserts THAT
//       value at index 0. If the tests shared one region (state bled), whichever
//       ran second would still see the first test's element at index 0 and its
//       `xs[0] == <own value>` assert would FAIL. Fresh-per-test regions make
//       both hold.

mod Main

// A `Bag` effect with a bundled `test { }` mock over a `List<Int>` state field.
// The single op `push(n)` appends its argument — shared by both tests, and
// mutating shared state, exactly like the stdlib `Log` mock's `info`.
effect Bag {
  fn push(n: Int) -> Unit
  test {
    state {
      xs: List<Int> = [],
    }
    fn push(n: Int) -> Unit { xs.append(n) }
  }
}

// The SHARED user fn both tests call. Its effect row names `Bag`, which has no
// production provider, so `Bag::push` routes to the bundled mock under
// `ckc test` (E2). Emitted once for the whole object (P2.6).
fn store(n: Int) -> Unit effect Bag {
  Bag::push(n);
}

// Test ONE stores `1` into its own fresh region and reads it back at index 0.
test fn stores_one(b: Bag) effect Assert {
  store(1);
  Assert::equal(b.xs[0], 1, "test one sees its own store at index 0");
}

// Test TWO stores `2` into its own fresh region and reads it back at index 0. A
// shared/bled region from `stores_one` would put `1` at index 0 and flip this
// assert to `passed: false`; a fresh region makes it hold.
test fn stores_two(b: Bag) effect Assert {
  store(2);
  Assert::equal(b.xs[0], 2, "test two sees a fresh region, its own store at index 0");
}

actor Main {
  fn spawn() {}
  test {}
}
