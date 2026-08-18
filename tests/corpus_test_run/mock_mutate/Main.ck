// mock_mutate — the E4 gating fixture: a mocked effect whose bundled `test { }`
// mock MUTATES a `List` state field via `.append`, plus a `seed fn` that runs
// (clears the list) before the test body.
//
// E3 built the mock-owned state region and made it READABLE (no mutation). E4
// adds the write side:
//
//   (1) method-call-sugar lowering — `xs.append(42)` / `xs.clear()` (which
//       resolve to `MethodCall` but did not lower) now lower to an in-place list
//       mutation on the mock's owned `(ptr, len)` header;
//   (2) `.append` growth from empty — `xs` starts `[]` (len 0) and grows;
//   (3) `seed fn` EXECUTION — `wipe` runs once at test entry, after the state
//       init and before the test body (`seed_keyword` / `mock_testing_model`:
//       seeds are setup-only, the test never calls them);
//   (4) read-back of appended elements through the header's real `len`.
//
// `Bag` has NO production provider, so `Bag::add()` routes to the bundled mock
// under `ckc test` (E2). The test appends `42` twice and reads both back.

mod Main

// An effect with a bundled `test { }` mock whose `List<Int>` state field is
// mutated. `xs` starts EMPTY (`[]`) — `.append` must grow it from length 0.
// The op body `fn add` appends one element; the `seed fn wipe` clears the list
// (harmless on the already-empty start, but proves seed execution mutates the
// same owned region).
effect Bag {
  fn add() -> Unit
  test {
    state {
      xs: List<Int> = [],
    }
    fn add() -> Unit { xs.append(42) }
    seed fn wipe() -> Unit { xs.clear() }
  }
}

// A fn under test that calls the interface op; its effect row names `Bag`.
fn do_add() -> Unit effect Bag {
  Bag::add()
}

// The test binds the mock as a parameter `b`. The `wipe` seed runs first
// (clearing the empty list), then two `do_add()` calls each reach `Bag::add`,
// which appends `42` to the mock's owned list. The test then reads both
// appended elements back via `b.xs[0]` / `b.xs[1]`. Both asserts hold, so the
// test PASSES.
test fn appends_twice(b: Bag) effect Assert {
  do_add();
  do_add();
  Assert::equal(b.xs[0], 42, "first append readable");
  Assert::equal(b.xs[1], 42, "second append readable");
}

actor Main {
  fn spawn() {}
  test {}
}
