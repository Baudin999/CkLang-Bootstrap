# Problem class: a collection cannot be BUILT element by element

**Cells: 6** · **The library says so in its own words.**

CkLang can read a list and it cannot write one. There is no spelling for
"produce a new collection from an old one", so every producing function in the
stdlib is written in a form that is admittedly the wrong one, and that form
does not lower either.

## The mechanism

`tests/corpus/stdlib/List.ck:150-164` records the measurement, in the library's
own comment:

> Every function below builds a NEW collection, and CkLang has no way to say
> that today. Both constructor spellings were measured: `[v, ..rest]` in
> expression position is E0048 (no spread form), and a slot write `out[i] = v`
> does not parse (E0036 — `with mut` takes an expression, not an lvalue). What
> remains is `++`, which is unimplemented (E0728) but at least TYPE-checks…
>
> This is why they are recursive rather than `while<64>` loops. The iterative
> form is the right one — one reservation, n stores, docs/lowering.md LC9 —
> and the recursion reserves a fresh n-slot buffer per level, O(n²) frame in a
> language that reserves for real. It is written this way because the right
> way is unwritable, and that is precisely the argument for landing a
> slot-write.

Three spellings, three refusals:

| spelling | position | outcome |
|---|---|---|
| `[v, ..rest]` | EXPRESSION | E0048 "expected expression" — no spread form |
| `out[i] = v` | STATEMENT | E0036 — `with mut` takes an expression, not an lvalue |
| `[v] ++ acc` | EXPRESSION | type-checks, E0728 — no impl answers `++` |

The recursive fallback then hits a fourth wall: `[v, ..rest]` in PATTERN
position does not lower (`ck_lower/src/lower/match_test.rs:347`,
`LowerError::UnsupportedMatch`), and the `rest` it binds narrows the bound so
it cannot be handed back to its own parameter.

## The cells

| cell | observed | which wall |
|---|---|---|
| `list_cons_match_arm` | `lower: UnsupportedMatch` | the cons PATTERN, isolated |
| `list_rest_binder_narrows_the_bound` | `typecheck: E0702` | the narrowed tail, isolated |
| `list_fn_map` | `lower: UnsupportedMatch` | producer, via the recursive fallback |
| `list_fn_filter` | `lower: UnsupportedMatch` | producer |
| `list_fn_reverse` | `lower: UnsupportedMatch` | producer |
| `list_fn_zip` | `lower: UnsupportedMatch` | producer, into a tuple element |

## Worked examples

### 1. The cons pattern, with nothing else in the way

```ck
mod Main

fn head_of_3(xs: List<Int, 3>) -> Int =
  match xs {
    [] -> 0,
    [v, ..rest] -> v
  }

fn main() -> Int =
  match [20, 22, 0, 0]::List<Int, 4> {
    [] -> 0,
    [v, ..rest] -> v + head_of_3(rest)
  }
```

The types are spelled so they agree — `rest` of a `List<Int, 4>` is
`List<Int, 3>`, which is what `head_of_3` takes. It still does not lower:
`match_test.rs` has no arm for a list pattern.

### 2. The bound narrows, so recursion cannot close

```ck
mod Main

fn rec<8> tail_sum(xs: List<Int, 4>) -> Int =
  match xs {
    [] -> 0,
    [v, ..rest] -> v + tail_sum(rest)      // <-- typecheck: E0702
  }

fn main() -> Int = tail_sum([20, 22, 0, 0])
```

`ck_types/src/match_list.rs:258` binds `rest` at `List<T, N - fixed>` — the
size argument decremented, saturating at 0. The bound is part of type identity
and generics are invariant, so `List<Int, 3>` is not `List<Int, 4>` and the
recursive call is an argument/parameter mismatch.

**This is why recursion over a list cannot be written today at all**, which is
in turn why every producer in the library is shaped the way it is.

### 3. What the producer actually looks like

`List.ck:166`:

```ck
fn rec<64> reverse_onto<n: Size>(xs: List<Int, n>, acc: List<Int, n>) -> List<Int, n> =
  match xs {
    [] -> acc,
    [v, ..rest] -> reverse_onto(rest, [v] ++ acc)
  }
```

Everything wrong in one function: a cons pattern that does not lower, a `++`
that no impl answers, a size-generic parameter that dodges §2 only because it
is written as `<n: Size>` on the free function, and an O(n²) frame cost the
library itself calls out. The app that calls it is trivial:

```ck
mod Main

fn main() -> Int {
  let xs: List<Int, 8> = [1, 2, 3];
  let r = Sliceable::reverse(xs);        // <-- lower: UnsupportedMatch
  42
}
```

`map`, `filter` and `zip` are the same shape with a different body.

## What one fix clears

There are two candidate fixes and they are NOT equivalent:

**(a) Land a slot-write.** Give the language a form that means "reserve n
slots, store into slot i". The library's own comment argues for this: it is
LC9's shape, it is O(n) frame instead of O(n²), and it lets `map`/`filter`/
`reverse`/`zip` be rewritten as `while<64>` loops that use only machinery that
already lowers. The library gets *better*, not merely compiling. It turns ONE
cell green on its own (`list_fn_reverse`); `map` and `filter` still want a
closure and `zip` still wants a tuple element, so they move to a different
refusal. See "What this class does NOT depend on" below.

**(b) Lower the cons pattern and widen the rest-binder rule.** This makes the
existing recursive source work as written. It clears the same four producers
plus the two isolated probes — six cells — but it blesses the O(n²) form the
library says is wrong.

Recommended: **(a) first, then (b)**. (a) is the form the language wants and
lets the library be rewritten into shapes that already lower. (b) is still owed
— `[v, ..rest]` is CkLang and a pattern that does not lower is a gap — but it
should land as its own decision, not as the only way to get `map` working.

## What this class does NOT depend on

Corrected 2026-08-19. An earlier version of this section claimed `map` and
`filter` sit behind `problem_payload_layout.md` because "`filter`/`find` return
`Option`". Both halves were wrong. `filter` returns `List<Int, n>`
(`List.ck:244`), and neither it nor `filter_ints` (`List.ck:178-184`) mentions
`Option` anywhere. `find` is not a cell of this class at all; it belongs to
`problem_payload_layout.md`, which owns it. **No cell in this class touches a
payload-carrying union**, so payload layout gates none of the six and does not
have to land first.

The real dependencies are elsewhere, and they are why (a) alone clears fewer
cells than it looks:

| cell | also needs | so (a) alone leaves it at |
|---|---|---|
| `list_fn_reverse` | nothing | **green** |
| `list_fn_map` | a closure (`Fn(Int) -> Int` param, `List.ck:238`) | `codegen: Unsupported` |
| `list_fn_filter` | a closure (`Fn(Int) -> Bool` param, `List.ck:244`) | `codegen: Unsupported` |
| `list_fn_zip` | the positional tuple element (`problem_tuples.md`) | `lower: ListLayout` |

`reverse` and `zip` are the two producers that take no `Fn` at all
(`List.ck:147`, `List.ck:288`). `reverse` is the only one of the four that
needs nothing but the producer form, which is why it is the right first cell.
