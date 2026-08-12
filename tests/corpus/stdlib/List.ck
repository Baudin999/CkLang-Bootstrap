// List — impl. The public surface and the bound law are in List.ckh; read that
// first, because every signature here is a consequence of one sentence: `n` is
// a maximum, not a length, so a tail and a transform both give the bound back
// unchanged.
//
// THE SHAPE OF EVERY FUNCTION IN THIS FILE. Two arms, `[]` and `[v, ..rest]`,
// and a `rec<n>` bound that IS the list's own maximum — the recursion cannot
// take more steps than the list has slots, so the bound is derived rather than
// guessed. Nothing here allocates, nothing here computes an address, and the
// words `Region`, `Alloc` and `Floor` do not appear. A sequence is taken apart
// with the cons pattern; that is what it is for.
//
// ARM SEPARATOR: list-pattern arms need the COMMA. Without it the parser reads
// `[v, ..rest]` as an index expression on the previous arm's value and
// cascades (E0301 + E0079 + parse noise) — recorded in the capability cell
// `list_cons_match_arm`.

mod List

// ── Interrogation ───────────────────────────────────────────────────────────

fn rec<64> len<T, n: Size>(xs: List<T, n>) -> usize =
  match xs {
    [] -> 0::usize,
    [v, ..rest] -> 1::usize + len(rest)
  }

fn is_empty<T, n: Size>(xs: List<T, n>) -> Bool =
  match xs {
    [] -> true,
    [v, ..rest] -> false
  }

fn head<T, n: Size>(xs: List<T, n>) -> Option<T> =
  match xs {
    [] -> Option::None,
    [v, ..rest] -> Option::Some(v)
  }

// The tail keeps the bound. `rest` is a view over the same buffer one element
// along; `n` describes the slots, and the slots did not change.
fn tail<T, n: Size>(xs: List<T, n>) -> List<T, n> =
  match xs {
    [] -> []::<T, n>,
    [v, ..rest] -> rest
  }

fn rec<64> last<T, n: Size>(xs: List<T, n>) -> Option<T> =
  match xs {
    [] -> Option::None,
    [v, ..rest] ->
      match rest {
        [] -> Option::Some(v),
        [w, ..more] -> last(rest)
      }
  }

fn rec<64> at<T, n: Size>(xs: List<T, n>, i: usize) -> Option<T> =
  match xs {
    [] -> Option::None,
    [v, ..rest] ->
      match i == 0::usize {
        true -> Option::Some(v),
        false -> at(rest, i - 1::usize)
      }
  }

// ── Membership and search ───────────────────────────────────────────────────

fn rec<64> contains<T: Equals, n: Size>(xs: List<T, n>, v: T) -> Bool =
  match xs {
    [] -> false,
    [w, ..rest] ->
      match w == v {
        true -> true,
        false -> contains(rest, v)
      }
  }

// Walks with an explicit cursor rather than adding to the recursive result,
// so the `None` case does not have to invent a position to not-return.
fn index_of<T: Equals, n: Size>(xs: List<T, n>, v: T) -> Option<usize> =
  index_from(xs, v, 0::usize)

fn rec<64> index_from<T: Equals, n: Size>(xs: List<T, n>, v: T, at: usize) -> Option<usize> =
  match xs {
    [] -> Option::None,
    [w, ..rest] ->
      match w == v {
        true -> Option::Some(at),
        false -> index_from(rest, v, at + 1::usize)
      }
  }

// ── Rearrangement ───────────────────────────────────────────────────────────

// Accumulator-passing, so the recursion is a single pass rather than a concat
// per element. `acc` carries the same bound throughout — the reversed prefix
// can never need more slots than the whole list has.
fn reverse<T, n: Size>(xs: List<T, n>) -> List<T, n> =
  reverse_onto(xs, []::<T, n>)

fn rec<64> reverse_onto<T, n: Size>(xs: List<T, n>, acc: List<T, n>) -> List<T, n> =
  match xs {
    [] -> acc,
    [v, ..rest] -> reverse_onto(rest, [v] ++ acc)
  }

fn rec<64> take<T, n: Size>(xs: List<T, n>, k: usize) -> List<T, n> =
  match k == 0::usize {
    true -> []::<T, n>,
    false ->
      match xs {
        [] -> []::<T, n>,
        [v, ..rest] -> [v] ++ take(rest, k - 1::usize)
      }
  }

fn rec<64> drop<T, n: Size>(xs: List<T, n>, k: usize) -> List<T, n> =
  match k == 0::usize {
    true -> xs,
    false ->
      match xs {
        [] -> []::<T, n>,
        [v, ..rest] -> drop(rest, k - 1::usize)
      }
  }

// The one bound that moves, and it moves by arithmetic in the signature: the
// result can hold `a + b`, so that is what it says. Recursion is over `xs`
// only, so `rec<a>`.
fn rec<64> concat<T, a: Size, b: Size>(xs: List<T, a>, ys: List<T, b>) -> List<T, a + b> =
  match xs {
    [] -> ys,
    [v, ..rest] -> [v] ++ concat(rest, ys)
  }

// Stops at the shorter list — the pair arms are exhaustive over both scrutinees
// because either being empty ends the walk.
fn rec<64> zip<A, B, a: Size, b: Size>(xs: List<A, a>, ys: List<B, b>) -> List<Tuple<A, B>, a> =
  match xs {
    [] -> []::<Tuple<A, B>, a>,
    [x, ..xrest] ->
      match ys {
        [] -> []::<Tuple<A, B>, a>,
        [y, ..yrest] -> [(| x, y |)] ++ zip(xrest, yrest)
      }
  }

// ── Higher-order ────────────────────────────────────────────────────────────

// The bound is preserved exactly. `map` changes what is in each slot, never
// how many slots there are — so `List<A, n>` in, `List<B, n>` out, and the
// element type is the only thing that moved.
fn rec<64> map<A, B, n: Size>(xs: List<A, n>, f: Fn<A, B>) -> List<B, n> =
  match xs {
    [] -> []::<B, n>,
    [v, ..rest] -> [f(v)] ++ map(rest, f)
  }

// Same bound, fewer elements. This is the transform case of the bound law: a
// filtered list is not a differently-typed list, it is the same type holding
// less.
fn rec<64> filter<T, n: Size>(xs: List<T, n>, keep: Fn<T, Bool>) -> List<T, n> =
  match xs {
    [] -> []::<T, n>,
    [v, ..rest] ->
      match keep(v) {
        true -> [v] ++ filter(rest, keep),
        false -> filter(rest, keep)
      }
  }

// The left fold. `sum`, `max`, `min`, `all` and `any` below are each one call
// to this with the operation named.
fn rec<64> reduce<T, Acc, n: Size>(xs: List<T, n>, init: Acc, step: Fn<Acc, T, Acc>) -> Acc =
  match xs {
    [] -> init,
    [v, ..rest] -> reduce(rest, step(init, v), step)
  }

fn rec<64> find<T, n: Size>(xs: List<T, n>, keep: Fn<T, Bool>) -> Option<T> =
  match xs {
    [] -> Option::None,
    [v, ..rest] ->
      match keep(v) {
        true -> Option::Some(v),
        false -> find(rest, keep)
      }
  }

// Vacuously true on the empty list, and short-circuits on the first failure.
fn rec<64> all<T, n: Size>(xs: List<T, n>, keep: Fn<T, Bool>) -> Bool =
  match xs {
    [] -> true,
    [v, ..rest] ->
      match keep(v) {
        true -> all(rest, keep),
        false -> false
      }
  }

// Vacuously false on the empty list, and short-circuits on the first success.
fn rec<64> any<T, n: Size>(xs: List<T, n>, keep: Fn<T, Bool>) -> Bool =
  match xs {
    [] -> false,
    [v, ..rest] ->
      match keep(v) {
        true -> true,
        false -> any(rest, keep)
      }
  }

// ── Numeric folds ───────────────────────────────────────────────────────────

fn sum<n: Size>(xs: List<Int, n>) -> Int =
  reduce(xs, 0, (acc: Int, v: Int) => acc + v)

// `max`/`min` cannot be a bare `reduce`: the empty list has no answer, so the
// accumulator is an `Option<T>` and the step decides against what is already
// held. That is the fold, not an exception to it.
fn max<T: Ord, n: Size>(xs: List<T, n>) -> Option<T> =
  reduce(xs, Option::None, (acc: Option<T>, v: T) =>
    match acc {
      Option::None -> Option::Some(v),
      Option::Some(best) ->
        match v > best {
          true -> Option::Some(v),
          false -> acc
        }
    })

fn min<T: Ord, n: Size>(xs: List<T, n>) -> Option<T> =
  reduce(xs, Option::None, (acc: Option<T>, v: T) =>
    match acc {
      Option::None -> Option::Some(v),
      Option::Some(best) ->
        match v < best {
          true -> Option::Some(v),
          false -> acc
        }
    })
