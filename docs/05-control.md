# 5. Control flow

There are exactly two branching primitives — `if` and `match` — and every loop
carries a declared bound. Nothing here is a convention; each is a refusal you
can trigger.

---

## Functions

```ck
fn is_digit(b: byte) -> Bool = (b >= 48) && (b <= 57)

fn quotient(a: Int, b: Int) -> Int effect Panic {
   match divides(a, b) {
      true  -> a / b
      false -> Panic::raise(Refusal::Inexact, "…")
   }
}

fn listen(p: i64) -> Unit {}
```

Four body shapes, one declaration form:

| shape | example |
|---|---|
| a block | `fn f() -> Int { … }` |
| `= expr` | `fn f() -> Bool = a && b` |
| the floor seam | `fn iadd<T>(a: T, b: T) -> T = intrinsic.iadd(a, b)` |
| none at all | `fn at(r: Region, i: Int) -> u8` — a signature, in a `.ckh` |

A function declares up to 16 parameters. The full header, in order, is:

```
fn  rec<N>?  name  <generics>?  ( params )  -> ret?  effect …?  where …?  body?
```

The `effect …` slot is the **effect row**, and it is not optional decoration: a
body that calls an operation of `Panic`, `Assert` or any other effect must name
it, or the compiler refuses with `E0413`. See
[chapter 10](10-effects.md#effect-rows).

---

## `if`

An expression, always:

```ck
let x = if 1 < 2 { 40 } else { 5 };
```

```ck
fn main() -> Int {
   if (true && false) || !false { 42 } else { 7 }
}
```

Both arms are blocks — there is no `if a then b else c` ternary form. Chained
`else if` is a bounded repetition (up to 16 links), not recursion:

```ck
if is_space(b) {
   at with mut at + 1;
} else if (b == 47) && (src[at + 1] == 47) {
   at with mut end_of_line(src, at, live);
} else if is_digit(b) {
   …
} else {
   …
}
```

---

## `match`

```ck
fn value_of(node: Node) -> Int =
   match node.shape {
      Shape::Lit -> node.value,
      Shape::Add -> values[node.left] + values[node.right],
      Shape::Div -> quotient(values[node.left], values[node.right]),
   }
```

Arms are separated by `,`, and a trailing comma is permitted. An arm's body is
an expression or a block. Up to 64 arms.

**Guards** use `when` *(DELIVERED)*:

```ck
fn grade(n: Int) -> Int =
   match n {
      0 -> 1,
      k when k > 10 -> 2,
      _ -> 3,
   }
```

Match over a `data` union binds payloads positionally:

```ck
match t {
   Tree::Leaf    -> 0,
   Tree::Node(v) -> v,
}
```

> **DESIGNED:** matching over an **`or`-union of types** — the language's own
> recoverable-error idiom — does not lower (`UnsupportedMatch`, probe
> `07-match-over-union`).

---

## Loops carry their bound

### `while<N>`

*(DELIVERED.)* There is no unbounded loop construct. The declared bound is the
feature:

```ck
let mut n: Int = 0;
while<16> n < 10 {
   n with mut n + 1;
}
```

Omit the bound and the compiler tells you why it will not accept it:

```
error[E0123]: a `while` loop must declare its iteration bound: `while<N>` —
there is no unbounded loop; indefinite work is a scheduled actor
```

Read that second clause carefully. It is not "add a number to make me happy."
Indefinite work is not a loop in this language; it is an actor with a mailbox
([chapter 9](09-actors.md)). The bound is a claim about a computation that ends.

**The bound is enforced at run time by a raise, not by silently stopping.**
`Bounds::exceeded` raises `IterationBound::Exceeded` through the ordinary raise
machinery: trappable like anything else, and untrapped it crashes the actor with
a boundary report ([chapter 8](08-errors.md)).

**Where good bounds come from.** Not from a literal you picked. From the plex:

```ck
fn lex<n, m>(src: List<byte, n>, live: Int, into: List<Token, m>) -> Int {
  let mut at: Int = 0;
  while<n> at < live {
     …
  }
}
```

`n` is the source plex's own capacity. A token needs at least one byte, so the
source can hold at most `n` of them — exact in both directions, and the
obligation comes from the instantiation rather than from the code. The same
source is unbounded when `n` is unknown and bounded when it is 111.

> **DESIGNED:** `while<n>` over a **const-generic** rather than a literal is
> `E0124` today (probe `05-while-const-generic`). Until it closes, a loop bound
> and its plex's capacity are two places holding one number.

### `for`

```ck
for i in 0..count {
   values[i] with mut value_of(nodes[i], env, values);
}
```

`for` binds a pattern over an iterable and needs no bound of its own — the
iterable carries it.

> **DESIGNED — and this one is worth stating plainly.** `for` **does not lower
> today**, over a range or over a list. `ckc sizes` reports it as unbounded:
>
> ```
> fn total                      72 B + unbounded
>   call.0.<body>: ForIterable — the body did not lower, so its allocations are unknown
> ```
>
> and any function reaching it fails `E0760`. Probes `08-for-over-list` and this
> chapter's own range case both stand open. **Write `while<N>` today.**

### `rec<N>`

Recursion is legal; unbounded recursion is not. A recursive function declares
the frames it reserves:

```ck
fn rec<8> down(n: Int) -> Int = if n == 0 { 0 } else { down(n - 1) }
```

```
fn down                       81 B
  frame (this activation)     9 B
  stack (deepest call chain)  81 B
  rec<8>: a bounded cycle reserves frame x (N+1)
```

`rec<N>` is `while<N>` for the call graph, and the same law. Exceeding it is a
`StackOverflow` raise, not a segmentation fault — the reservation is real
memory, computed before the program starts.

---

## `defer`, `return`, `trap`

```ck
defer Tick::stop(h);
return 1;
trap (e: Refusal) { … }
```

`defer` runs at scope exit, including on a raise. `return` takes an optional
value. `trap` binds a raised error **by type** and is covered in
[chapter 8](08-errors.md).

---

## The statement forms, in full

The grammar's statement alternation is closed, and this is all of it:

```
let   defer   return   trap   while   for   if   match   expr ;
```

A block holds up to 256 statements plus an optional tail expression. An empty
block (`{}`) and a tail-only block (`{ 3 }`) both derive — you see the first in
`Operators.ck`'s own `&&` body and in every `fn spawn() -> Unit {}`.

---

**Next:** [Operators](06-operators.md)
