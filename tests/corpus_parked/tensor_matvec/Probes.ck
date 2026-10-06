// Probes — the CkLang-native `test fn` surface of the tensor stone, in two
// halves. HALF ONE: the PURE laws of the surface (relu, the indexing law
// `offset_of`, the free-transpose symmetry, the neuron algebra) asserted
// through CkLang's own testing library (`Assert`, the dogfood_tests pattern).
// HALF TWO: deliberate PROBES of what a `test fn` body itself can hold —
// `while<N>` + `let mut`, nested loops, `match`, local-helper + cross-module
// call nesting, `Assert::equal` over every scalar kind and over `String`,
// many asserts, many test fns. Every test below PASSES; the walls the probing
// found are named — a wall found and named is the deliverable.
//
// THE WALLS (found, named, not fixed — the dogfood_tests_run.rs precedent):
//
//   MEMORY (debt #57, the root wall). A `test fn` body cannot acquire or touch
//   memory: `Alloc::os_acquire` and `Floor::load`/`store` do not lower on the
//   test-fn emission path → `codegen failed: unsupported Floor IR form`. This
//   wall follows the CALL GRAPH, not just the syntactic test-fn body: a test fn
//   calling a helper `fn` whose body does the acquire/load/store walls exactly
//   the same, and the reported span lands on the `Floor::load::<Int>` leaf
//   (probed 2026-07-19; both the direct and the through-helper form
//   RE-VERIFIED the same day against the current workspace build). So
//   `Tensor::dot`/`matvec` (which load per element) are unreachable from a
//   `test fn` too — the memory kernels stay under `fn main` in Main.ck, and
//   the pure halves are all that a `test fn` can hold.
//   A `Region`-typed test-fn PARAMETER hits the same wall; a `Bytes::of_str` +
//   `Floor::load` detour type-checks but dies in the Cranelift VERIFIER on the
//   test-fn path (the IDENTICAL code exits 42 under `fn main`).
//
//   STRING CONCAT (`++`) is NOT a wall — a retraction (2026-07-19). An earlier
//   probe pinned `"a" ++ "b"` in a `test fn` as a codegen wall; that was an
//   artifact of a STALE DEPLOYED `ckc` (the ~/.local/bin launcher's older
//   release build). The current workspace build lowers it green (minimal
//   repro re-run, plus string_eq under `ckc test` — whose one FAILED test is
//   its by-design soft-assert demonstration, not a red). The lesson is
//   process, not language: pin walls against the WORKSPACE build
//   (`cargo build -p ckc`), never the deployed launcher.
//
//   ASSERT SURFACE (dogfood precedent, re-confirmed by shape): `Assert::check`
//   and `Assert::equal` are the only wired forms; `Assert::guard` → E0503,
//   `Assert::any` → E0301 (clean compile errors, not silent no-ops).
//
// WHAT A `test fn` CAN hold (all green below): pure scalar arithmetic, the
// full `while<N>` + `let mut` register-loop shape (single and nested), `match`
// in value and statement position, local-helper `fn`s and cross-module calls
// into `Tensor`, `Assert::equal` over `usize`/`Int`/`Bool`/`String`, and many
// asserts / many test fns — discovery runs every one in file-then-declaration
// order.

mod Probes

// --- HALF ONE: the pure laws of the surface ----------------------------------

// The rectifier: positive passes through, zero and negative rectify to 0.
test fn relu_rectifies_at_zero() effect Assert {
  Assert::equal(Tensor::relu(7), 7, "relu passes a positive through");
  Assert::equal(Tensor::relu(0), 0, "relu of zero is zero");
  Assert::equal(Tensor::relu(0 - 68), 0, "relu rectifies a negative to zero");
}

// relu's algebraic edges: idempotence (`relu(relu(x)) == relu(x)`), the ±1
// boundary around the kink, and large magnitudes (no overflow, no float drift).
test fn relu_edges_and_idempotence() effect Assert {
  Assert::equal(Tensor::relu(Tensor::relu(9)), Tensor::relu(9), "relu is idempotent on a positive");
  Assert::equal(Tensor::relu(Tensor::relu(0 - 9)), Tensor::relu(0 - 9), "relu is idempotent on a negative");
  Assert::equal(Tensor::relu(1), 1, "just above the kink passes");
  Assert::equal(Tensor::relu(0 - 1), 0, "just below the kink rectifies");
  Assert::equal(Tensor::relu(1000000), 1000000, "a large positive passes unchanged");
  Assert::equal(Tensor::relu(0 - 1000000), 0, "a large negative rectifies to zero");
}

// The indexing law, row-major 3×4 over Int lanes (row_stride 32, col_stride 8):
// cell (1,2) lives at byte 48; corner (0,0) at 0; last cell (2,3) at 88.
test fn offset_law_addresses_row_major_cells() effect Assert {
  Assert::equal(Tensor::offset_of(0::usize, 0::usize, 32::usize, 8::usize), 0::usize, "corner cell at byte 0");
  Assert::equal(Tensor::offset_of(1::usize, 2::usize, 32::usize, 8::usize), 48::usize, "cell (1,2) at byte 48");
  Assert::equal(Tensor::offset_of(2::usize, 3::usize, 32::usize, 8::usize), 88::usize, "cell (2,3) at byte 88");
}

// The indexing law at degenerate geometries — each is a real view:
//   • zero row_stride is a BROADCAST view: every row maps to the same byte;
//   • zero col_stride is a COLUMN vector: the column index never moves;
//   • a 1×1 view is byte 0 for any strides.
test fn offset_law_degenerate_geometries() effect Assert {
  Assert::equal(Tensor::offset_of(0::usize, 2::usize, 0::usize, 8::usize), 16::usize, "broadcast: row 0, col 2 at byte 16");
  Assert::equal(Tensor::offset_of(99::usize, 2::usize, 0::usize, 8::usize), 16::usize, "broadcast: any row, col 2 is the SAME byte 16");
  Assert::equal(Tensor::offset_of(3::usize, 0::usize, 8::usize, 0::usize), 24::usize, "column vector: row 3 at byte 24");
  Assert::equal(Tensor::offset_of(3::usize, 7::usize, 8::usize, 0::usize), 24::usize, "column vector: the col index never moves the address");
  Assert::equal(Tensor::offset_of(0::usize, 0::usize, 64::usize, 16::usize), 0::usize, "the 1×1 corner is byte 0 for any strides");
}

// The free transpose IS the law's symmetry: cell (r,c) under (rs,cs) is the
// same byte as cell (c,r) under (cs,rs) — no data ever needs to move. Held at
// four points, including the diagonal (where r==c makes the swap an identity).
test fn transpose_is_the_offset_symmetry() effect Assert {
  Assert::equal(
    Tensor::offset_of(1::usize, 2::usize, 32::usize, 8::usize),
    Tensor::offset_of(2::usize, 1::usize, 8::usize, 32::usize),
    "swapped strides address the same byte");
  Assert::equal(
    Tensor::offset_of(2::usize, 0::usize, 32::usize, 8::usize),
    Tensor::offset_of(0::usize, 2::usize, 8::usize, 32::usize),
    "symmetry holds at the row edge");
  Assert::equal(
    Tensor::offset_of(1::usize, 3::usize, 32::usize, 8::usize),
    Tensor::offset_of(3::usize, 1::usize, 8::usize, 32::usize),
    "symmetry holds at an interior cell");
  Assert::equal(
    Tensor::offset_of(2::usize, 2::usize, 32::usize, 8::usize),
    Tensor::offset_of(2::usize, 2::usize, 8::usize, 32::usize),
    "on the diagonal the swap is an identity");
}

// The neuron algebra, PURE (no memory): with the dot result pinned to the
// literal 32 (what `dot([1,2,3],[4,5,6])` yields under `fn main`), the
// activation `relu(dot + bias)` fires or rectifies by bias alone — the exact
// facts Main.ck's exit-42 chain checks, minus the region.
test fn neuron_algebra_over_literals() effect Assert {
  Assert::equal(Tensor::relu(32 + (0 - 30)), 2, "bias −30 fires: relu(2) = 2");
  Assert::equal(Tensor::relu(32 + (0 - 100)), 0, "bias −100 rectifies: relu(−68) = 0");
  Assert::equal(Tensor::relu(32 + 0), 32, "zero bias passes the pre-activation through");
  Assert::equal(Tensor::relu(32 + 10), 42, "positive bias raises the firing");
}

// --- HALF TWO: probes of what a `test fn` body can hold -----------------------

// A local pure helper `fn` defined in this module.
fn sq(x: Int) -> Int = x * x

// A local helper that nests into a Tensor fn (test fn → helper → Tensor::relu).
fn relu_then_double(x: Int) -> Int = Tensor::relu(x) + Tensor::relu(x)

// PROBE: `while<N>` + `let mut` — the register-loop shape — in a test fn body.
test fn while_mut_loop_sums() effect Assert {
  let mut i: usize = 0::usize;
  let mut acc: Int = 0;
  while<4096> i < 5::usize {
    acc with mut acc + 1;
    i with mut i + 1::usize;
  }
  Assert::equal(acc, 5, "a loop of five increments accumulates to five");
}

// PROBE: NESTED `while<N>` + `let mut` — the matvec walk shape over pure counters.
test fn nested_while_counts() effect Assert {
  let mut r: usize = 0::usize;
  let mut total: Int = 0;
  while<4096> r < 3::usize {
    let mut c: usize = 0::usize;
    while<4096> c < 4::usize {
      total with mut total + 1;
      c with mut c + 1::usize;
    }
    r with mut r + 1::usize;
  }
  Assert::equal(total, 12, "a 3×4 nested walk visits twelve cells");
}

// PROBE: `match` in value position inside a test fn body.
test fn match_in_test_body() effect Assert {
  let r = match 3 > 2 {
    true  -> 100
    false -> 200
  };
  Assert::equal(r, 100, "match selects the true arm");
}

// PROBE: deep call nesting — test fn → local helper → Tensor fn.
test fn deep_call_nesting() effect Assert {
  Assert::equal(sq(6), 36, "the local helper squares");
  Assert::equal(relu_then_double(7), 14, "helper folds through Tensor::relu twice");
  Assert::equal(relu_then_double(0 - 3), 0, "a negative rectifies before doubling");
}

// PROBE: `Assert::equal` over each scalar kind — usize, Int, and Bool operands.
test fn equal_over_scalar_kinds() effect Assert {
  Assert::equal(2::usize + 3::usize, 5::usize, "usize equality");
  Assert::equal(2 + 3, 5, "Int equality");
  Assert::equal(3 > 2, true, "Bool equality holds (true)");
  Assert::equal(2 > 3, false, "Bool equality holds (false)");
}

// PROBE: `Assert::equal` over `String` values (the memcmp value compare). Plain
// equality lowers and passes; `++` concat is the walled case (see the header).
test fn equal_over_strings() effect Assert {
  Assert::equal("ck", "ck", "equal string literals compare equal");
  Assert::equal("mat", "mat", "a second equal-literal pair, distinct bytes");
}

// PROBE: many asserts in a single test fn body — all observed, none dropped.
test fn many_asserts_one_body() effect Assert {
  Assert::equal(1, 1, "assert 1");
  Assert::equal(2, 2, "assert 2");
  Assert::equal(3, 3, "assert 3");
  Assert::equal(4, 4, "assert 4");
  Assert::equal(5, 5, "assert 5");
  Assert::equal(6, 6, "assert 6");
  Assert::equal(7, 7, "assert 7");
  Assert::equal(8, 8, "assert 8");
}
