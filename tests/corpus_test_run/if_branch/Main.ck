// if_branch — surface `if` as a person writes it. Three shapes, one per
// function, and none of them is a toy: a classification chain, a validation
// guard, and a filter inside a loop are what conditionals are actually FOR.
//
// `if` is not vocabulary — it is sugar. The resolver rewrites
// `if c { t } else { e }` into `match c { g when g -> t, _ -> e }`
// (`ck_resolve/src/lower/if_lower.rs`), so nothing below reaches a HIR node,
// a Floor IR form or a codegen arm that `match` did not already have. That is
// exactly why this app is worth having: every OTHER gate for `if` is a unit
// test on one stage, and only a whole program proves the desugar survives all
// of them at once.
//
//   `grade` — an `else if` chain, five bands deep. `else` takes either a block
//   or another `if`, so a chain is plain nesting; the bands are ordered, and
//   a transposed pair changes the answer for every score in the overlap.
//
//   `clamp` — two `else`-less guards in STATEMENT position, neither carrying a
//   `;`. An `if` with no `else` yields `Unit`: it is a branch, not a value
//   (`docs/syntax.md` §Conditionals), and its closing `}` terminates the
//   statement the way `for` and `while<N>` do (`BlockExprStmt`, owner ruling
//   2026-08-10). Both edges are exercised — `clamp` is called below with an
//   argument under the floor, one over the ceiling, and one in range.
//
//   `passing` — an `if` inside a `for` body: a merge nested inside a loop, the
//   shape where a branch has to leave the loop's back-edge intact.
//
// `main` is itself the twelfth-deep `else if` chain that checks all three, and
// each broken property has its own exit code (1..11); all eleven holding exits
// **42**. Verified by mutation, not just by passing: deleting `clamp`'s upper
// guard exits 9, deleting the `if` inside `passing`'s loop exits 11, and
// transposing the first two links of `grade`'s chain exits 1. Gated by
// `ck_driver/tests/if_branch_run.rs`.

mod Main

fn grade(score: Int) -> Int {
  if score > 89 {
    4
  } else if score > 79 {
    3
  } else if score > 69 {
    2
  } else if score > 59 {
    1
  } else {
    0
  }
}

fn clamp(n: Int) -> Int {
  let mut v = n;
  if v < 0 {
    v with mut 0;
  }
  if v > 100 {
    v with mut 100;
  }
  v
}

fn passing() -> Int {
  let mut n = 0;
  for s in [95, 42, 71, 12, 88] {
    if s > 69 {
      n with mut n + 1;
    }
  }
  n
}

fn main() -> Int {
  if grade(95) != 4 {
    1
  } else if grade(85) != 3 {
    2
  } else if grade(75) != 2 {
    3
  } else if grade(65) != 1 {
    4
  } else if grade(20) != 0 {
    5
  } else if grade(90) != 4 {
    6
  } else if grade(89) != 3 {
    7
  } else if clamp(0 - 5) != 0 {
    8
  } else if clamp(150) != 100 {
    9
  } else if clamp(42) != 42 {
    10
  } else if passing() != 3 {
    11
  } else {
    42
  }
}
