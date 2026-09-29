# 4. Bindings and mutation

## `let`

```ck
record Point { x: Int, y: Int }

let p = Point { x: 40, y: 2 };   // p can never change
let mut at: Int = 0;             // at can change, but only through `with mut`
```

Both `let` and the trailing `;` are mandatory, and that is deliberate: a binding
is greppable. You can find every place a name comes into existence with one
search, and there is no second spelling that also introduces one.

The type annotation is optional where inference settles it and required where it
does not:

```ck
let mut n: Int = 0;
let xs: List<Int, 4> = [1, 2, 3, 4];
```

A binding is immutable unless you write `mut`. `mut` is not a modifier on the
type — it is the binding side of the language's single mutation operator, and
the two are written together or not at all.

---

## There is no assignment operator

`=` binds. It never re-binds. **The language has no `x = y` statement**, no
`+=`, no `++`, no `--`.

Mutation has exactly one surface: **`with`**. It has two forms, and the
difference is whether the original changes:

```ck
record Account { balance: Int, limit: Int }

let mut acct = Account { balance: 100, limit: 200 };

// In place: acct itself changes. Needs `let mut`.
acct.balance with mut acct.balance + 50;
// acct is now   { balance: 150, limit: 200 }

// A copy: raised is a new value, acct is untouched. Needs no `mut`.
let raised = acct with { limit: 250 };
// raised is     { balance: 150, limit: 250 }
// acct is still { balance: 150, limit: 200 }
```

| form | meaning |
|---|---|
| `target with mut value` | write `value` into `target`, in place |
| `value with { … }` | a **new** value, equal to `value` except where stated |

Why one operator instead of the familiar two dozen? Law 2. `=`, `+=`, `[i] =`
and `.field =` are four spellings of one act, and every one of them is a place a
mutation can hide from a reader scanning for state changes. `with` is the word
you grep for.

### `with mut` in practice

*(DELIVERED.)* The target may be a record field, a whole record, a local, or a
list slot. Each program below runs and returns the value in its last comment.

A record field:

```ck
record Account { balance: Int, limit: Int }

fn main() -> Int {
   let mut acct = Account { balance: 100, limit: 200 };
   acct.balance with mut acct.balance + 50;
   acct.balance                                    // 150
}
```

The whole record, replaced at once:

```ck
fn main() -> Int {
   let mut acct = Account { balance: 100, limit: 200 };
   acct with mut Account { balance: 0, limit: 250 };
   acct.balance + acct.limit                       // 0 + 250 = 250
}
```

A local, counted up by a loop:

```ck
fn main() -> Int {
   let mut at: Int = 0;
   while<8> at < 5 {
      at with mut at + 1;
   }
   at                                              // 5
}
```

One slot of a list:

```ck
fn main() -> Int {
   let mut squares: List<Int, 4> = [0, 0, 0, 0];
   let mut i: Int = 0;
   while<4> i < 4 {
      squares[i] with mut i * i;                   // squares[i] becomes i²
      i with mut i + 1;
   }
   squares[3]                                      // [0, 1, 4, 9], so 9
}
```

`squares[i] with mut …` writes one slot in place. There is no allocation and no
growth: `squares` is `List<Int, 4>`, and 4 is a number the compiler knows. What
is checked at run time is the length. The literal wrote all four slots, so each
store here is an overwrite below `len`, and a store past `len` would raise
*(DELIVERED — [chapter 3](03-types.md#capacity-is-not-length).)*

**Without `mut`, the write is refused.** `let at: Int = 0;` followed by
`at with mut at + 1;` is `E0746`, and the same write into a plain `let` list's
slot stops at `lower: WithMutTarget` (cell
`list_element_store_into_a_plain_let_refuses`).

> **Defect:** a record **field** of a plain `let` is not refused. With `let acct`
> instead of `let mut acct`, the first program above compiles, writes, and
> returns 150. `E0746` covers only a bare local (`ck_types/src/construct.rs`,
> `synth_with_mut`). Fixture `with_mut_field_of_a_plain_let_runs` pins it and
> fails the day it is refused.

### `with` as a copy

*(DELIVERED.)*

```ck
fn main() -> Int {
   let acct = Account { balance: 100, limit: 200 };
   let raised = acct with { limit: 250 };
   raised.limit - acct.limit                       // 250 - 200 = 50
}
```

The copy form needs no `mut` on either side, because nothing is written: `raised`
is a new value and `acct` is untouched, which is why the difference is 50 and
not 0.

---

## `defer`

```ck
let path = "myfile.md"::String<64>;
let fd = Floor::openat(-100, path, 0, 0);   // open for reading
defer Floor::close(fd);                     // runs when this block ends
```

`defer` runs its expression when the enclosing scope ends — including when the
scope ends because something raised. Opening and closing are written together,
in adjacent lines, so a reader sees both at once, and a raise between them
cannot leak the descriptor.

Because the language has no allocator, `defer` is not about freeing memory. It
is about *registrations*: a file descriptor that must close, a tick that must
stop.

---

## Blocks are expressions

A block's last expression, written without a `;`, is its value. `if` is an
expression too, so a function whose body is one `if` needs no `return`:

```ck
record Point { x: Int, y: Int }

fn sign(n: Int) -> Int {
   if n < 0 { 0 - 1 } else { 1 }
}

fn main() -> Int {
   let p = Point { x: 40, y: 2 };
   p.x + p.y * sign(5)                  // 40 + 2 * 1 = 42
}
```

> **DESIGNED:** `return` is the early-exit form and takes an optional value:
>
> ```ck
> fn clamp(n: Int) -> Int {
>    if n > 100 { return 100; }
>    n
> }
> ```
>
> `ckc check` calls this clean and codegen stops at `Unsupported` (cell
> `explicit_return_statement`, fixture `return_does_not_lower`).

---

## Shadowing bites in actors

*(DELIVERED — a live trap worth knowing.)* Inside an actor, the receiver is in
scope as `c`. A local named `c` shadows it, and the actor desugar — which
rewrites your `send` into a call taking `c.sup` and `c.id` — then reads the
wrong `c`:

```ck
actor Main {
   fn spawn() -> Unit {
      let c: ActorRef<Counter::Counter> = Actor::start::<Counter::Counter>();
      c.send(Counter::Ping {});
   }
}
```

```
error[E0718]: no field `sup` on type `ActorRef<Counter>`
```

Name the local something else — `peer`, `sink`, `counter` — and it checks clean.
The diagnostic points at the desugared line, which is how you can tell what
happened.

---

**Next:** [Control flow](05-control.md)
