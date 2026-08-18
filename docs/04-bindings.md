# 4. Bindings and mutation

## `let`

```ck
let p = Point { x: 40, y: 2 };
let mut at: Int = 0;
let base = Floor::mmap((K)::usize);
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

Mutation has exactly one surface: **`with`**.

```ck
w.a with mut w.a + 1;      // in place — requires a `mut` binding
let v = w with { a: 2 };   // a copy, with one field replaced
```

Two forms, one word:

| form | meaning |
|---|---|
| `target with mut value` | write `value` into `target`, in place |
| `value with { … }` | a **new** value, equal to `value` except where stated |

Why one operator instead of the familiar two dozen? Law 2. `=`, `+=`, `[i] =`
and `.field =` are four spellings of one act, and every one of them is a place a
mutation can hide from a reader scanning for state changes. `with` is the word
you grep for.

### `with mut` in practice

*(DELIVERED.)* The target may be a local, a record field, or a list slot:

```ck
let mut w: W = W { a: 1, b: 40 };
w.a with mut w.a + 1;
w.a + w.b                         // 42
```

```ck
while<n> at < live {
   at with mut at + 1;
}
```

```ck
for i in 0..count {
   values[i] with mut value_of(nodes[i], env, values);
}
```

That last line is worth pausing on. `values[i] with mut …` writes one slot of a
plex the caller supplied. There is no allocation, no growth, and no bounds
question at run time — `values` is `List<Int, v>` and `v` is a number the
compiler knows.

> **DESIGNED:** `with mut` over a **whole record-typed local** —
> `t with mut Tally { a: 1, b: 0 };` — does not lower today
> (`LowerError::WithMutTarget`, probe `09-with-mut-record`). Replacing one field
> works; replacing the whole plex does not, which is why several units in the
> tree carry loose scalars where a record belongs. See
> [chapter 15](15-gaps.md).

### `with` as a copy

*(DELIVERED.)*

```ck
let w: W = W { a: 1, b: 40 };
let v = w with { a: 2 };
v.a + v.b                        // 42
```

The copy form needs no `mut` on either side, because nothing is written: `v` is
a new value and `w` is untouched.

---

## `defer`

```ck
let h = Floor::tick(beat, cell, 7, 30000000);
defer Tick::stop(h);
```

`defer` runs its expression when the enclosing scope ends — including when the
scope ends because something raised. The standard library's tick lifecycle law
is written as exactly this pair: the registration and its teardown are written
together, in adjacent lines, so a reader sees both at once.

Because the language has no allocator, `defer` is not about freeing memory. It
is about *registrations* — a tick that must stop, a file descriptor that must
close.

---

## Blocks are expressions

A block's last expression, written without a `;`, is its value:

```ck
fn main() -> Int {
   let p = Point { x: 40, y: 2 };
   p.x + p.y
}
```

There is no `return` needed, and `if` is an expression, so this is ordinary:

```ck
fn main() -> Int {
   if (true && false) || !false { 42 } else { 7 }
}
```

`return` exists for early exit and takes an optional value:

```ck
return 1;
```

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
