// mock_state — the E3 gating fixture: a mocked effect whose bundled `test { }`
// mock carries an initialized `state { }` block, READ (no mutation) both by the
// mock's own operation body and by the `test fn` via `param.field`.
//
// This is compile-time dependency injection for tests (`docs/effects.md` ·
// "Mocks as parameters"; `docs/impl/runtime/R6-mocked-effects.md`). E2 routed a
// test's effect-parameter ops to the bundled mock but was mechanism-only: the
// mock op body had to lower with Assert-only constructs, because mock-owned
// `state { }` was not built. E3 builds the per-instance state region, initializes
// it from the `state { }` field initializers, and makes it READABLE:
//
//   (i)   in the mock op body via a bare sibling reference (`count`), and
//   (ii)  in the test body via `param.field` (`s.count`, `s.items[0]`).
//
// Mutation (`with`, `.append`) and `seed fn` EXECUTION ride E4; nothing here
// mutates the region.
//
// `Store` has NO production provider, so `Store::peek()` routes to the bundled
// mock under `ckc test`. The three passing asserts prove the region exists,
// is initialized from the `state { }` initializers, and is readable two ways.

mod Main

// An effect with a bundled `test { }` mock whose `state { }` block is
// initialized and read. `count` is a scalar (`Int`) state field; `items` a
// `List<Int>` state field. The op body `fn peek` reads the scalar state field
// `count` as a bare sibling reference — proof (i).
effect Store {
  fn peek() -> Unit
  test {
    state {
      count: Int = 3,
      items: List<Int> = [10, 20, 30],
    }
    fn peek() -> Unit { Assert::check(count == 3, "op reads scalar state") }
  }
}

// A fn under test that calls the interface op; its effect row names `Store`.
fn do_peek() -> Unit effect Store {
  Store::peek()
}

// The test binds the mock as a parameter `s`. Calling `do_peek()` reaches
// `Store::peek`, which reads `count` from the mock's state region (proof i). The
// test then reads the same region via `s.count` (scalar, proof ii) and
// `s.items[0]` (a list-state element, proof ii). All three asserts hold, so the
// test PASSES.
test fn reads_mock_state(s: Store) effect Assert {
  do_peek();
  Assert::equal(s.count, 3, "test reads scalar state");
  Assert::equal(s.items[0], 10, "test reads list-state element");
}

actor Main {
  fn spawn() {}
  test {}
}
