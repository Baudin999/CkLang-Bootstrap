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

// No `test fn` here reads this mock's state any more: codegen's mock-state
// tier, the only thing that could lower `s.field` on a mock parameter, was
// never wired (the driver passed no mock regions) and was deleted with
// `redesign_lists.md` V1. The effect-mock wiring (#45) brings the tests back.

actor Main {
  fn spawn() {}
  test {}
}
