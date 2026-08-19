# Problem class: a lambda type-checks and has no emission

**Cells: 5**

The `Fn(T, U) -> R` spelling parses. A lambda literal `(x: Int) => x + 1` types
against it. Nothing downstream can emit either one, so the type system is ahead
of the backend by exactly one feature, and every higher-order function in the
stdlib is stranded on the far side of the gap.

## The mechanism

Two halves, and both are missing:

1. **The lambda VALUE.** `(x: Int) => x * 2` has no lowering — it reaches
   codegen as an unsupported expression form. There is no closure
   representation, no captured-environment plan, and no call form for
   "call the function this parameter holds".
2. **The higher-order PARAMETER.** `f: Fn(Int) -> Int` names a value the frame
   cannot hold, so even a lambda-free call through such a parameter has
   nowhere to put the callee.

`list_fn_reduce` shows a third, adjacent wall: `reduce`'s accumulator is a
METHOD-level type parameter (`fn reduce<Acc>(init: Acc, …)`), and a `let mut`
at an unsubstituted `Acc` is `LowerError::MutLocalShape` — `mut_lower.rs`
resolves the binder's shape from its type, and `Acc` has none yet. So `reduce`
stops before the closure wall is even reached.

## The cells

| cell | observed | which half |
|---|---|---|
| `list_fn_type_spelling` | `codegen: Unsupported` | the `Fn(T) -> R` parameter + a lambda, isolated |
| `list_fn_all` | `codegen: Unsupported` | a lambda passed to `reduce` |
| `list_fn_any` | `codegen: Unsupported` | `all`'s dual |
| `list_fn_sum` | `codegen: Unsupported` | a lambda, no `Option` stacked on it |
| `list_fn_reduce` | `lower: MutLocalShape` | the generic accumulator, one wall EARLIER |

## Worked examples

### 1. The mechanism with no library in the way

```ck
mod Main

fn apply(f: Fn(Int) -> Int, x: Int) -> Int = f(x)

fn main() -> Int = apply((n: Int) => n + 10, 32)
```

Should be 42. It parses, it resolves, it type-checks, and codegen has no
emission for either the lambda or the indirect call. This is the whole class in
five lines — fix this cell and the rest are library reachability.

### 2. `sum` — the cleanest library instance

The app:

```ck
mod Main

fn main() -> Int {
  let xs: List<Int, 8> = [1, 2, 3];
  let s = Numeric::sum(xs);              // <-- codegen: Unsupported
  42
}
```

The library (`List.ck:292`):

```ck
fn sum(c: List<Int, n>) -> Int =
  Foldable::reduce(0, (acc: Int, v: Int) => acc + v, c)
```

`sum` is chosen as the probe because it stacks NOTHING else: the accumulator is
`Int` (no payload layout), the bound is inferred, the result is a scalar. What
is left is the lambda, and the lambda is what stops it.

### 3. `all` / `any` — the same fold, two identities

`List.ck:264`:

```ck
fn all(keep: Fn(Int) -> Bool, c: List<Int, n>) -> Bool =
  Foldable::reduce(true, (acc: Bool, v: Int) => acc && keep(v), c)

fn any(keep: Fn(Int) -> Bool, c: List<Int, n>) -> Bool =
  Foldable::reduce(false, (acc: Bool, v: Int) => acc || keep(v), c)
```

Two closures in play at once — the caller's `keep`, held in a parameter, and
the fold's step, written as a literal. Both need the same missing thing.

```ck
mod Main

fn main() -> Int {
  let xs: List<Int, 8> = [1, 2, 3];
  let a = Filterable::all((x: Int) => x > 0, xs);   // <-- codegen: Unsupported
  42
}
```

### 4. `reduce` — stopped one wall earlier

`List.ck:274`:

```ck
fn reduce<Acc>(init: Acc, step: Fn(Acc, Int) -> Acc, c: List<Int, n>) -> Acc {
  let mut acc: Acc = init;          // <-- lower: MutLocalShape
  let mut i: usize = 0::usize;
  while<64> i < c.len {
    acc with mut step(acc, c[i]);
    i with mut i + 1::usize;
  }
  acc
}
```

`mut_lower.rs:140-205` decides a `let mut` binder's shape from its checked
type: one `Int` word, a record frame, or a list descriptor. An unsubstituted
`Acc` is none of them. So `reduce` is a **two-fault cell** — it needs
method-level type parameters stamped (see `problem_size_generics.md`) AND the
closure. Fix it last in this class.

## What one fix clears

Land a closure representation and an indirect-call form. `list_fn_type_spelling`
is the whole feature in one file; the other four are the same feature reached
through the library.

Ordering caution: `all`/`any`/`sum` all route through `reduce`, so they will
only turn green once BOTH the closure and `reduce`'s generic accumulator are
answered. If closures land first, expect `all`/`any`/`sum` to move from
`codegen: Unsupported` to `lower: MutLocalShape` — progress, not a regression,
but the cells stay BROKEN until the generic stamp lands too.

## Fix order inside the class

1. `list_fn_type_spelling` — no library, no generics, no `Option`. The feature
   alone.
2. `list_fn_reduce`'s `Acc` — a method-level type parameter that never gets
   stamped. This is shared with `problem_size_generics.md`.
3. `sum`, then `all` / `any` — they fall out of 1 + 2.
