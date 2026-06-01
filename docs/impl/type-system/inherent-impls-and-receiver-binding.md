# Inherent impls & receiver binding

**Status:** ⬜ design (decided 2026-06-01); supersedes the *first-parameter* receiver rule
documented in [TY5](TY5-method-call-sugar.md) and the *static-methods-on-a-trait*
open item there. Touches [TY5](TY5-method-call-sugar.md) (method resolution / receiver binding),
[TY6](TY6-construction-and-projection.md) (statics live on the `::` projection path), and
[TY7](TY7-exhaustive-match-and-narrowing.md) (variant-level methods are gated by narrowing).
Design keystone: [traits-and-dispatch.md · Method-call sugar](traits-and-dispatch.md#method-call-sugar--closing-the-resolvers-wall).

This doc fixes three things the original TY5 design left implicit or got the wrong way round:

1. **Which parameter the receiver binds** — the **last**, not the first.
2. **Where a type's own behaviour lives** — an **inherent `impl Foo`**, not a hand-written trait.
3. **Where statics are allowed to live** — only on the **inherent impl** (closed, concrete), never
   on an open polymorphic trait.

Privacy of inherent methods is **deliberately left open** — see [Open: privacy](#open-privacy).

---

## 1. Receiver binding is data-last

CkLang has [no privileged `self`](../../traits.md): a method is an ordinary function whose
*receiver* is one of its parameters. The question is *which* one. The decision (2026-06-01):

> **The receiver binds the *final* parameter, and that parameter's type must be exactly the
> trait's primary type variable `T`. Every parameter before it is an explicit argument the caller
> supplies. `r.f(a, b)` desugars to `Tr::f(a, b, r)`.**

This **reverses** the landed TY5 behaviour, which bound the receiver to `params.first()` and checked
`assignable(receiver, params[0])`. The new rule checks `assignable(receiver, params.last())` and
requires `params.last()`'s type to be the bare primary var.

### Why data-last

- **Currying & pipelines (the load-bearing reason).** CkLang intends automatic currying and partial
  application later. Under data-last, `Tr::f(a, b)` is a clean partial application *awaiting its
  subject*, and `r.f(a, b)` becomes literally `r |> Tr::f(a, b)` — the method dot and a future
  F#/Elm/Haskell-style pipe are **one mechanism** ("drop this value in the trailing slot"). First-param
  binding makes the dot and the pipe fight.
- **The right prior.** For a curried language the relevant AI prior is Ramda/Elm/Haskell (data-last),
  not Rust/Python `self`-first.
- **It costs nothing structurally.** The receiver parameter (`t: T`) exists either way; data-last only
  moves the arg-check index. What it buys (pipe unification) is real; what it costs (one index) is not.

### The trailing-`T` rule, by example

Given `trait Examples<T>`:

| Declaration | Method-callable? | Why |
|---|---|---|
| `fn one(t: T) -> Unit` | ✅ | final param is exactly `T`; receiver binds `t`. |
| `fn two() -> Unit` | ❌ | no trailing `T` — nothing to bind the receiver to. |
| `fn three(t: T, s: String)` | ❌ | final param is `String`, not `T`; the `T` is present but not last. |
| `fn four(t: T, s: String, v: T)` | ✅ | final param `v: T` binds the receiver; the **leading** `t: T` is a free arg the caller passes. `b.four(x, "s")` → `Examples::four(x, "s", b)`. |

So the rule reduces to: **the final parameter must be the bare primary var `T`; the receiver binds
there; everything before it is explicit.** A trailing `List<T>` is *not* a receiver slot — the
receiver is a `T`, not a `List<T>`. Methods with no trailing `T` (`two`, `three`) are simply not
callable via `.`; they are not an error in themselves, they are just not methods.

This is a **declaration-time** property, not a call-site one, and it fires **only when the intent is
unambiguous** — i.e. when a `T`-typed parameter *exists* but is not last:

- `fn wrong(t: T, s: String)` → **E0730 receiver parameter must be the final parameter**. The method
  clearly *means* to bind a `T` receiver (it has one) but put it in the wrong place. Primary on the
  mis-placed `t: T`; remedy: move it to the final position.
- `fn two()` (no `T` parameter at all) → **not E0730**. There is no receiver to misplace; the method is
  simply not callable via `.` (it is a static, or only `Tr::two()`-callable). Absence of a `T` param is
  a legal non-method, not an error.

Firing E0730 at declaration time avoids the confusing downstream surface this would otherwise produce —
a receiver-type mismatch (E0702) or a spurious method-not-found (E0728) at every call site.

---

## 2. Open traits vs. inherent impls

There are exactly two kinds of behaviour-bearing block, and the **name** tells them apart:

| | **Open trait** | **Inherent impl** |
|---|---|---|
| Syntax | `trait Show<T> { … }` + `impl Show<Cat> { … }` | `impl Foo { … }` (no trait) |
| Name | distinct from any type | **equals the type/variant name** |
| Purpose | behaviour shared / abstracted across many types | one type's own behaviour |
| Impls | many (one per implementing type) | **exactly one, ever** |
| Receiver methods | required to have a trailing `T` (§1) | required to have a trailing `Foo` (§1, with `T = Foo`) |
| **Statics** (receiver-less) | **forbidden** | **allowed** |

Reading a header tells you which world you are in: same-name → closed/inherent, distinct-name →
open/polymorphic. That is manifest — the distinction is visible, not inferred.

### Inherent behaviour is `impl Foo`, not a trait

A trait you write *only* to attach one type's behaviour is indirection with no polymorphism payoff.
So a type's own methods/statics live in an **inherent impl** named after the type:

```
record Person {
  name: String(64)
  age:  Int
}

impl Person {
  // static — receiver-less, dispatched on the concrete type via `::`
  fn adult(name: String(64)) -> Person {
    Person { name: name, age: 18 }
  }

  // method — explicit trailing `self: Person` (the receiver), immutable `with`, returns a new Person
  fn renamed(newName: String(64), self: Person) -> Person {
    self with { name: newName }
  }
}

let p: Person = Person::adult("Ada")        // static: name the type, `::` projects
let q: Person = p.renamed("Ada Lovelace")   // method: `.` binds the receiver into trailing `self`
```

`impl Foo` is sugar over the same coherence/data-last machinery as any trait: `p.renamed("…")`
resolves to `impl-Person::renamed("…", p)` through the **same** resolution path as every other method,
so there is no second method-resolution mechanism. The earlier "synthetic un-nameable trait" idea is
dropped — the inherent impl is nameable (it *is* the type's name) and does the work explicitly.

### Why statics are allowed on the inherent impl but not on open traits

A static is a **receiver-less** member — `Person::adult("Ada")` produces a `Person` with no subject to
dot. On an **open** trait this would be *return-type dispatch* (`T::zero()` with `T` abstract, resolved
by the demanded output type through a bound) — which is exactly the checking-mode propagation that
[synthesis-only inference](inference.md#the-one-mode) refuses. So a *constructor trait* was
already unreachable; forbidding statics on open traits subtracts nothing.

On the **inherent** impl there is no hole: `Person::adult` dispatches on the **concrete, known** type
`Person`. There is exactly one inherent impl, so there is no search and no output-type guessing. The
static resolves on the `::` projection path ([TY6](TY6-construction-and-projection.md)), turbofish-pinned
where a type variable would otherwise be needed (`Zero::<Int>::…` style).

The split, stated once:

- **Open trait** → every method needs a trailing-`T` receiver; **no statics** (the return-type-dispatch
  hole synthesis-only declines).
- **Inherent impl** → may hold receiver methods **and** receiver-less statics, *because* it is closed
  and concrete.

### Generic construction has no `T::zero()`

A consequence worth stating: because there are no constructor traits, generic code cannot conjure a
`T` from nothing (`fn sum<T composes Zero>(xs) { let acc = T::zero() … }` is **not** expressible). The
manifest fallback is to pass the value explicitly — `fn sum<T>(xs: List<T>, identity: T, …)` — which is
on-brand (everything visible) and strains only at boundary deserialization, which is already deferred /
dynamic ([future directions](../../../README.md)).

---

## 3. Variant-level inherent impls

Because `data Foo { Bar, Bas }` desugars to namespaced record-types `Foo::Bar` / `Foo::Bas`, an
inherent impl can attach to a **variant**:

```
data Foo { Bar, Bas }

impl Foo {                       // behaviour shared by every Foo
  fn tag(self: Foo) -> String(8) { … }
}

impl Foo::Bar {                  // behaviour specific to the Bar variant
  fn payload(self: Foo::Bar) -> Int { … }
}

let f: Foo = Foo::Bar { … }
f.tag()                          // ok — f is a Foo

match f {
  is Foo::Bar -> f.payload()     // ok ONLY after narrowing to Bar
  is Foo::Bas -> …
}
```

`f.payload()` is illegal on a bare `Foo` and legal once narrowed to `Foo::Bar` — variant-specific
behaviour **gated by exhaustive-match narrowing** ([TY7](TY7-exhaustive-match-and-narrowing.md)). The
narrowing is TY7's; the resolution under it is TY5's.

---

## 4. Exactly one inherent impl, in the defining module

> **A type has at most one `impl Foo`, and it must live in the module that *defines* `Foo`.**

This is [closed-modules](../../../README.md) applied: no orphan inherent impls, no third party bolting
behaviour onto a type it does not own. It reuses the duplicate-impl machinery (E0709 territory) with its
own diagnostic for the inherent case. The strictness is the point — one place to look for a type's
behaviour, enforced.

---

## 5. Mutation: `with` now, `local mut` deferred

The example methods return a **new** value via `with` (uniform copy-override): `self with { name: … }`
produces a fresh `Person`, needs **zero** new machinery, and composes with no-GC / arenas /
send-is-serialize as-is. **This is the shipped story.**

In-place mutation — `local mut name: String` + `self.name = newName -> Unit` — is a **separate,
deferred decision**. Actor-*local* mutation is not forbidden (the real invariant is "no shared *mutable*
memory", see [capability-vs-scope](../memory-model/README.md)), so it is *expressible* — but it reopens
the **proposed** capability lattice and competes head-on with [`Buffer`](../memory-model/buffers-and-spans.md),
the already-locked explicit mutable-build primitive. Introducing a second mutation idiom before
reconciling it with `Buffer` is exactly the debt the gates exist to stop. **Deferred to the
ownership/capability pass; decide it there against `Buffer`, not as a record convenience keyword.**

---

## Open: privacy

How visibility works for **inherent-impl** methods is **unresolved** and to be iterated later.

What is *known*:

- **Open-trait methods are all public.** A trait is a public contract; "a private trait method is not a
  trait" ([modules.md](../../modules.md)). Unchanged.
- **Inherent methods are different** — a type legitimately has private helpers, so they cannot simply
  inherit the open-trait "all public" rule.

The likely shape (not yet locked) is to reuse the existing **structural** visibility rule
([modules.md](../../modules.md): location is the marker, no `pub` keyword): an inherent method is public
iff its signature appears in the module's `.ckh` header, private if it lives only in the `.ck` impl —
the same header/impl matching (E0401 / E0403) that module-level functions already use. That would make
inherent methods behave like the module's own functions (real privacy) rather than like open-trait
methods (all public). **But the header grammar does not yet declare inherent-impl method signatures,
and the interaction with the one-impl rule and with variant impls is unexamined.** Treat privacy as an
open question until that iteration.
