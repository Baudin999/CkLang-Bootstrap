// algorithms_MergeSort_trapped — merge sort in the FULL INTENDED CkLang, and
// the corpus's first algorithm written GENERIC OVER A TRAIT. `algorithms_DFS_trapped`
// probes the collection surface; this one probes the `trait` / `impl` surface,
// which is the least-exercised part of the language in the corpus today.
//
// WHY MERGE SORT, and not insertion sort. Insertion sort is a shorter program
// (`sort([x, ..rest]) = insert(x, sort(rest))`), but it exercises exactly one
// list pattern and one recursion. Merge sort needs THREE different shapes and
// so says three different things about the language:
//
//   * `deal` splits by CONSUMING TWO HEADS AT ONCE — `[a, b, ..rest]` — and
//     returns both halves in one value. That value is a NAMED TUPLE
//     (`(| left: …, right: … |)`, the sealed record-like form of the tuple
//     discipline, CLAUDE.md · "three forms"), not a `record`, because the pair
//     is a return shape and nothing else ever names it.
//   * `merge` is a two-list recursion decided by a `when` GUARD on the two
//     heads. The guard is what makes the sort stable, and it is one line.
//   * `sort` recurses on the halves and is generic in `T`, constrained
//     `where T is Ord<_>` (docs/traits.md · "Type constraints"), so the SAME
//     function sorts `Int` — which reaches the Prelude's `impl Ord<i64>` — and
//     `Score`, which reaches the `impl Ord<Score>` written below. Nothing in
//     `sort`, `merge` or `deal` mentions either type.
//
// THE BOUND COOPERATES WITH THE ALGORITHM, it does not fight it. `List<T, 16>`
// carries 16 as a MAXIMUM, length 0..=16 (docs/stdlib.md · "carries `N` as a
// maximum"), so both halves of a `List<T, 16>` are themselves `List<T, 16>` and
// `deal` needs no size arithmetic at all — no `n / 2` in a type, no
// `List<T, n>` parameterisation, no narrowing coercion. A language that made
// the bound EXACT rather than maximum would force `deal` to be generic in `n`
// and to compute `n / 2` at the type level; CkLang's choice makes the natural
// program the legal one. This is the clearest case in these five apps where
// bounded-everything makes the PROGRAM better rather than merely safer.
//
// RECURSION BOUNDS, derived not guessed:
//   * `deal` consumes two elements per activation over at most 16, so it
//     descends at most 8 times before the list is empty, plus the activation
//     that finds the base case: `rec<9>`.
//   * `merge` emits exactly one element per activation and there are at most
//     32 elements across the two lists, plus the base-case activation:
//     `rec<33>`.
//   * `sort` halves the list each level: 16 → 8 → 4 → 2 → 1, so 5 levels, and
//     the activation that finds a 0- or 1-element list: `rec<6>`.
//
// THE ANSWERS, hand-derived (no compiler ran these).
//
//   numbers = [5, 3, 8, 1, 9, 2, 7, 4]
//   deal    → left [5, 8, 9, 7]   right [3, 1, 2, 4]
//     sort [5, 8, 9, 7]: deal → [5, 9] / [8, 7]
//        sort [5, 9] → deal [5] / [9] → merge → [5, 9]
//        sort [8, 7] → deal [8] / [7] → merge → [7, 8]
//        merge [5, 9] [7, 8] → 5, 7, 8, 9
//     sort [3, 1, 2, 4]: deal → [3, 2] / [1, 4]
//        sort [3, 2] → [2, 3]      sort [1, 4] → [1, 4]
//        merge [2, 3] [1, 4] → 1, 2, 3, 4
//   merge [5, 7, 8, 9] [1, 2, 3, 4] → 1, 2, 3, 4, then 5, 7, 8, 9
//   ⇒ sorted = [1, 2, 3, 4, 5, 7, 8, 9]
//
//   scores  = [ada 7, bob 3, cy 7, dee 1]
//   deal    → left [ada 7, cy 7]   right [bob 3, dee 1]
//     sort left  → merge [ada 7] [cy 7]: `cy < ada` is `7 < 7` = false, so the
//                  LEFT head goes first → [ada 7, cy 7]   (this is stability)
//     sort right → merge [bob 3] [dee 1]: `1 < 3` → [dee 1, bob 3]
//   merge [ada 7, cy 7] [dee 1, bob 3] → dee 1, bob 3, then ada 7, cy 7
//   ⇒ ranked = [dee 1, bob 3, ada 7, cy 7]
//
// Exit 42 iff all five properties hold; each carries its own exit code (1..5).

mod Main

// ── The generic sort ────────────────────────────────────────────────────────

// Deal a list alternately into two halves — the head to the left, the second
// element to the right, and the rest dealt the same way. This is the split that
// needs no index and no length: it falls straight out of the two-head list
// pattern. Both halves are `List<T, 16>` because 16 is a maximum, not a length.
//
// Arms are COMMA-SEPARATED here, and that is load-bearing rather than
// cosmetic: without the comma, an arm body followed by a `[`-leading arm is
// consumed as an INDEX on that body. See `trap.md` · "The optional arm
// separator is not optional".
fn rec<9> deal<T>(xs: List<T, 16>) -> (| left: List<T, 16>, right: List<T, 16> |) =
  match xs {
    [] -> (| left: []::List<T, 16>, right: []::List<T, 16> |),
    [a] -> (| left: [a]::List<T, 16>, right: []::List<T, 16> |),
    [a, b, ..rest] -> {
      let halves = deal::<T>(rest);
      (| left: [a] ++ halves.left, right: [b] ++ halves.right |)
    }
  }

// Merge two ascending lists into one. The `when` guard is the whole ordering
// decision, and it is STRICT (`<`): on a tie the LEFT head is emitted first,
// which is exactly what makes the sort stable. `Ord<_>` is the only thing this
// function knows about `T`.
fn rec<33> merge<T>(xs: List<T, 16>, ys: List<T, 16>) -> List<T, 16> where T is Ord<_> =
  match xs {
    [] -> ys,
    [x, ..xrest] -> match ys {
      [] -> xs,
      [y, ..yrest] when y < x -> [y] ++ merge::<T>(xs, yrest),
      [y, ..yrest] -> [x] ++ merge::<T>(xrest, ys)
    }
  }

// Sort. A list of fewer than two elements is already sorted, and that is the
// whole base case — `[_, _, ..]` says "two or more" without a length probe.
fn rec<6> sort<T>(xs: List<T, 16>) -> List<T, 16> where T is Ord<_> =
  match xs {
    [_, _, ..] -> {
      let halves = deal::<T>(xs);
      merge::<T>(sort::<T>(halves.left), sort::<T>(halves.right))
    },
    _ -> xs
  }

// ── A user type with a user ordering ────────────────────────────────────────

// A leaderboard row. `Equals` and `Show` are auto-derived / declared by
// `composes` (docs/traits.md · "Auto-derive rules"); `Ord` is NOT auto-derived —
// "lexicographic-on-fields is rarely what you want" — so it is written out, and
// that written impl is the entire reason `sort` can order a `Score`.
record Score composes Equals, Show {
  player: String<8>,
  points: Int
}

// Lowest score first. Delegating to the `Int` field's own `Ord` is the same
// shape `Types.ck`'s world types use (`impl Ord<Color>` → `a.value < b.value`).
impl Ord<Score> {
  fn lt(a: Score, b: Score) -> Bool = a.points <  b.points
  fn le(a: Score, b: Score) -> Bool = a.points <= b.points
  fn gt(a: Score, b: Score) -> Bool = a.points >  b.points
  fn ge(a: Score, b: Score) -> Bool = a.points >= b.points
}

// ── The fixtures ────────────────────────────────────────────────────────────

fn numbers() -> List<Int, 16> =
  [5, 3, 8, 1, 9, 2, 7, 4]::List<Int, 16>

// Two players tie on 7. `ada` is dealt before `cy` and must stay before `cy`.
fn scores() -> List<Score, 16> =
  [
    Score { player: "ada"::String<8>, points: 7 },
    Score { player: "bob"::String<8>, points: 3 },
    Score { player: "cy"::String<8>,  points: 7 },
    Score { player: "dee"::String<8>, points: 1 }
  ]::List<Score, 16>

// ── The properties, in the language's own voice ─────────────────────────────
//
// `test fn` + `Assert::equal` is what CkLang means by "state a property"
// (docs/effects.md · "Writing tests"; docs/assert.md · "the soft-assert forms").
// These functions are pure, so no mock parameter is needed. `main` below states
// the SAME five properties as an exit-code pyramid, because that is what a
// runtime gate can observe today — see `trap.md` · "Two ways to say the same
// thing".

test fn sorts_the_numbers() effect Assert {
  Assert::equal(sort::<Int>(numbers()), [1, 2, 3, 4, 5, 7, 8, 9]::List<Int, 16>,
    "merge sort returns the ascending permutation of its input");
}

test fn sorting_is_idempotent() effect Assert {
  Assert::equal(sort::<Int>(sort::<Int>(numbers())), sort::<Int>(numbers()),
    "a sorted list sorts to itself — merge is order-preserving on ordered input");
}

test fn deals_alternately() effect Assert {
  Assert::equal(deal::<Int>(numbers()).left, [5, 8, 9, 7]::List<Int, 16>,
    "deal takes every other element, starting at the head");
}

test fn orders_a_user_type_through_its_own_impl() effect Assert {
  Assert::equal(sort::<Score>(scores())[0].player, "dee"::String<8>,
    "the lowest `points` sorts first, decided by `impl Ord<Score>` alone");
}

test fn is_stable_on_ties() effect Assert {
  Assert::equal(sort::<Score>(scores())[2].player, "ada"::String<8>,
    "ada and cy both score 7; ada was earlier in the input and stays earlier");
}

// ── The same five properties, as a runtime-observable exit code ─────────────

fn main() -> Int {
  let sorted = sort::<Int>(numbers());
  let ranked = sort::<Score>(scores());

  match sorted == [1, 2, 3, 4, 5, 7, 8, 9]::List<Int, 16> {
    true -> match sort::<Int>(sorted) == sorted {
      true -> match deal::<Int>(numbers()).left == [5, 8, 9, 7]::List<Int, 16> {
        true -> match ranked[0].player == "dee"::String<8> {
          true -> match ranked[2].player == "ada"::String<8> {
            true -> 42
            false -> 5
          }
          false -> 4
        }
        false -> 3
      }
      false -> 2
    }
    false -> 1
  }
}
