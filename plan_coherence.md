# plan_coherence.md — resolution: one definition per key, three key-spaces, never confused

This settles the **resolution model**: how a call in CkLang finds the one thing it
runs. It exists because a single, load-bearing invariant — **no overloading** — is
enforced by **three distinct mechanisms**, and confusing them (especially confusing
*generic instantiation* with *coherence*) is the recurring error this doc kills.

It is not a log. It is the law, stated once. When the code disagrees, the code is
wrong.

## 0. The one invariant — no overloading; every call resolves to exactly one body

CkLang has **no overloading**. You cannot write two functions of the same name
distinguished only by parameter type:

```ck
fn doSomething(x: Int) = …
fn doSomething(x: f64) = …     // ERROR — duplicate definition, not an overload set
```

Every call site resolves to **exactly one body**. That is the whole game. But
"exactly one" is guaranteed by three different mechanisms, each with its **own key**,
and the mechanisms are not interchangeable:

| the call | how many *source* bodies could answer it | mechanism | the key | duplicate error |
|---|---|---|---|---|
| `Mod::f(x)`, `Actor::f(x)`, `Effect::op(x)` | **one** — named by path | **N4 name resolution** (`ck_resolve/paths.rs`, `ProjectModuleTable`) | the qualified name | E0602 / E0304 |
| `f::<Int>(x)`, `f::<f64>(x)` for `fn f<T>` | **one** — a single generic body, specialized | **flattening** (closed-generic monomorphization, `ck_driver/…/mono.rs`) | *(not a dispatch — see §2)* | — |
| `a + b` → `Add.add(a,b)`, `r.method(x)` | **many** — independently-authored impls | **TY4 coherence** (`ck_types/coherence.rs`) | `(TraitId, TypeArity[≤6])` | E0709 |

The single sentence that separates them:

> **Coherence is the *one sanctioned place* in CkLang where a single name maps to
> many bodies.** Everywhere else, a name is one body. Generics do not create many
> bodies — they create one body with many *instances*.

## 1. The three mechanisms, exactly

### N4 — name resolution. Key = the qualified name.
`Mod::f`, `Actor::f`, `Effect::op`, an associated function / constructor
(`TimeSpan.seconds`, `List.Empty`) — each **path names exactly one definition**.
There is nothing to dispatch on; resolution is a scope lookup. Its uniqueness gate
is **duplicate-definition** (E0602/E0304): two definitions reachable by the same
path is an error. **This is where "no overloading" is enforced** — not in coherence.

### Flattening — closed-generic monomorphization. One body, N instances.
`fn doSomething<T>` is **one** body. A call `doSomething::<Int>(x)` **provides** the
type argument `T = Int`; the compiler stamps out a concrete instance
`doSomething$Int` from the one source body (and `doSomething$f64`, …, for every
type-argument tuple used across the closed program). CkLang generics are **closed
and link-time-total** — the whole program is known, so every instance is flattened
at link time; there is no dynamic dispatch and no dictionary. The type argument may
be given by the **turbofish** (`::<Int>`, the specialization pin, `plan_values_02`
§1b) or **synthesized** from the arguments — either way it *provides* `T`, it never
*selects* a body.

### TY4 — coherence. Key = `(TraitId, TypeArity[≤6])`. Many bodies, one chosen.
`Add<i8,i8,i8>`, `Add<Money<USD>,Money<USD>,Money<USD>>`, `Sub<Time,Time,TimeSpan>`
are **separate, independently-written bodies**. A call `a + b` → `Add.add(a, b)`
must **select** which body from the operand types. The coherence table maps
`(Trait, the ordered input-position TypeIds — max 6) → (ImplId, R)`, one hash probe,
no solver, no ranking. Its uniqueness gate is **impl overlap** (E0709): two impls
for the same `(Trait, TypeArity)` is an error. This is the sole exception to
"one name, one body," and coherence is precisely what keeps it unambiguous.

## 1a. Coherence is resolved at COMPILE TIME, on STATIC types — there is NO vtable

Coherence is a **compiler data structure consulted during checking**, not a runtime
table shipped in the binary. It dispatches on the **static type** the compiler
already knows for every expression (manifest typing + synthesis-only inference —
every type is visible or pinned), **never on a runtime type**. It is **static
(monomorphized) dispatch**, not virtual dispatch.

- `a + b` with `a: i8, b: i8`: the compiler probes `(Add, [i8, i8])` **at compile
  time**, gets the one `ImplId`, and lowers to a **direct, monomorphized call** —
  usually inlined to the single `Floor.iadd`. The table is **erased before codegen**;
  nothing of it survives into the binary.
- The value `a` carries **no type tag and no vtable pointer** — it is a bare `i8`
  machine word (the value-type law: "no box, no header, no tag", `plan_values_02`
  §4a). There is **nothing at runtime to dispatch on**.
- `T is Trait` is one hash probe the **compiler** performs (TY4b), yielding a
  resolved `ImplId`; the emitted code is a plain `call` (or inline), zero indirection.

This is the same class as a Rust trait method on a **concrete** type or a C++
**template** instantiation — **not** a C++ `virtual`, a Java interface call, or a Go
interface. CkLang has **no `dyn Trait`** (`ty.rs` Existential doc) and **no
subtyping**, so the dynamic-dispatch surface that would *require* a vtable does not
exist. There is no "trait object" a value can be, so there is no runtime type to
carry and no table to indirect through.

**The one runtime tag read — and why it is not this.** A `match` on an `or`-union or
a closed `Error` reads a **data discriminant** at runtime to pick a *branch*. That
is ordinary control flow — a tag-compare-and-jump over a closed, exhaustive tag set —
**not** function-body dispatch and **not** coherence: no table of function pointers
is involved. Method/operator resolution is always static; only value-level `match`
inspects a runtime tag, and even then it *jumps*, it does not indirect-call a slot.

## 1b. Generic impls — the key is the constructor + concrete tags; parameter positions wildcard

The key was described above as the *concrete* input-position TypeIds. That holds when
every impl is fully concrete (`Add<i8, i8, i8>`, `Add<Money<USD>, …>`). But an impl may
be **generic over a named lowercase parameter** (`plan_parameters.md`) — **one** body
covering many instantiations:

```ck
impl Concat<String<sa>, String<sb>, String<sa + sb>> { … }   // all sizes, one impl
impl Ord<List<T, n>> { … }                                   // all element types and bounds, one impl
```

There is no single fully-applied TypeId for such an impl, so the key **refines**: it is
the **head constructor** of each input position plus that position's **concrete**
arguments; positions filled by an **impl-generic parameter** are **wildcards** the impl
binds.

- `Add<Money<USD>, Money<USD>, …>` — `USD` is a **concrete tag** → **in** the key (that
  is why `USD` and `EUR` are separate impls; a duplicate is E0709).
- `Concat<String<sa>, String<sb>, …>` — `sa`/`sb` are **impl-generic** → **wildcard**;
  the key is `(Concat, [String, String])` — one row for every size pair.

Resolving a concrete call `String<2> ++ String<3>` matches the constructor + concrete-tag
positions and **captures** the parameters (`sa = 2`, `sb = 3`); **flattening** then
substitutes them and **const-evaluates** any computed result argument (`String<5>` — the
same `Add` impl at const-eval time, `plan_parameters.md` §4, gated on the `from_literal`
fork). This stays **one impl per pattern, no backtracking solver, no overlap ranking** —
the only refinement is that the key is *constructor + concrete tags*, not the
fully-applied TypeId. It is the mechanism `List`/`Map`/`Set` generic impls already
require; `Concat` adds a *computed* argument on top. A generic parameter must **never**
spawn a per-value row (256 rows for `Car<passengers>`): one generic impl, the parameter
captured.

## 2. The discriminator — *provide* vs *select* (the whole doc in one test)

When a call carries type information (`<Int>`, or inferred operand types), ask:

> **Is the type PROVIDING an argument to a body already known, or SELECTING among
> bodies not yet known?**

- **Providing** → the body is fixed (the generic `doSomething`); the type
  parameterizes it. This is **flattening**. There was never a choice of body.
- **Selecting** → the body is unknown until the types are looked up (`Add.add`
  could be any impl). This is **coherence**. The types *are* the lookup key.

That is the entire distinction. Same-looking machinery (types + specialization),
opposite direction: generics go *from a known body outward to instances*; coherence
goes *from types inward to find the body*.

## 3. The worked answer — `fn doSomething<T>` called at `<Int>` and `<f64>`

> **YES, this is flattening. NO, it is not coherence.**

`fn doSomething<T>(…)` in `mod A` is **one** definition, resolved by name
(`A::doSomething`, N4). The call sites `doSomething::<Int>(…)` and
`doSomething::<f64>(…)` in `mod B` **provide** `T = Int` and `T = f64` to that one
body. The compiler flattens two instances, `doSomething$Int` and `doSomething$f64`,
from the single source. There is **no selection among bodies** — there is one body,
substituted twice. The type arguments are *arguments*, exactly like value arguments,
just at the type level.

It would be coherence only if `doSomething` were a **trait method** with two
independently-written **impls** (`impl D<Int>`, `impl D<f64>`) that a bare call
`doSomething(x)` had to choose between by `x`'s type. It is not — it is a generic
function, so it is flattening.

The tell: a generic function's body is **identical for every `T`** (parametric —
"for all `T`, the same code"). Two trait impls have **different bodies** (ad-hoc —
"for this type, its own code"). One source body ⇒ flattening. Many source bodies ⇒
coherence.

## 4. Why it *feels* like coherence (and why that feeling is a trap)

After lowering, both produce a **set of type-specialized concrete functions** —
`doSomething$Int` / `doSomething$f64` from flattening, and `Add$i8` / `Add$Money`
from coherence. The *output shape* is the same, so the instinct is "same
mechanism." It is not. The **resolution is opposite**: flattening starts from a
resolved body and enumerates its instances (bookkeeping, no ambiguity); coherence
starts from an unresolved name and disambiguates by type (resolution of a real
choice). A monomorphization worklist keyed `(FnId, type-args)` is an *emission set*,
not a *dispatch table* — the `FnId` was already fixed by N4; the type-args were
given. Nothing was chosen.

## 5. Composition — a bounded generic uses BOTH, orthogonally

The two mechanisms are not rivals; they compose in a bounded generic:

```ck
fn show_all<T>(xs: List<T, N>) -> String where T is Show = …x.show()…
```

Called `show_all::<Money>(…)`:

1. **Flatten** `show_all` at `T = Money` — one concrete instance (the `<Money>`
   *provides* `T`). The bound `where T is Show` is checked here: coherence probes
   `(Show, [Money])`; a missing row is an error **at the instantiation site**.
2. **Inside** that instance, the call `x.show()` → `Show.show(x: Money)` is
   **resolved** by coherence to the one `impl Show<Money>` body.

Generics range over all `T` with **one** body (parametric); coherence supplies the
**per-type** body that generic body invokes (ad-hoc). Flattening provides the
concrete type; coherence selects the impl that type satisfies. A bounded generic
weaves them — it never blurs them.

## 6. What is therefore NOT in the coherence table

- **Free / module / actor functions** (`Mod::f`, `Actor::f`) — N4, keyed by name.
  They cannot overload (one body per name), so there is nothing to disambiguate by
  type; a type-keyed table would give them an empty `TypeArity` and buy nothing.
- **Generic function instances** (`doSomething$Int`) — flattening, not resolution.
- **Associated functions / constructors** (`TimeSpan.seconds(30)`, `List.Empty<T>`)
  — N4 path resolution (they may be *generic*, hence flattened, but never *dispatched*).
- **Effect operations** (`Effect::op`) — N4 qualified-path (deferred there,
  `ck_resolve/bodies.rs:18`).

Only **trait methods** and their **operator desugars** are coherence citizens —
because they are the only names with more than one body.

## 7. Locks and gates

1. **No overloading (locked).** A name resolves to one body. Two same-named
   definitions reachable by one path is E0602/E0304 — enforced by N4, **never** by
   coherence. Do not add a type-keyed disambiguation for free functions; the absence
   of overloading is why none is needed.
2. **Coherence is the sole many-bodies-one-name mechanism (locked).** Only trait
   impls (and the operators bound to them) live in the coherence table, keyed
   `(TraitId, TypeArity[≤6])`, `R` a determined output (`plan_traits` §1a). A
   non-trait construct that grows a type-directed body-selection is a design error —
   it is either a generic (flatten it) or an overload (forbidden).
3. **Flattening is emission, not dispatch (locked).** The monomorphization set is
   keyed `(FnId, type-args)` and enumerates instances of an already-resolved body.
   It performs no name lookup and no impl choice. It must never be conflated with,
   or merged into, the coherence table.
4. **Arch-test (error-level).** The coherence table's key type is `(TraitId,
   TypeArity)` and its population walks **only** `impl` declarations — never a free
   `fn`, never a generic instance. A free/associated function reaching the coherence
   table, or a coherence key without a `TraitId`, is a hard failure.
5. **Coherence is static (locked).** Dispatch is resolved at **compile time on
   static types** and lowered to **direct, monomorphized calls**; the table is
   **erased before codegen**. No vtable, no value type-tag, no `dyn Trait`, no
   subtyping — the dynamic-dispatch surface does not exist. Only value-level `match`
   reads a runtime discriminant, and that is control flow, not body dispatch. A
   value carrying a type tag/vptr for method dispatch, or any indirect-through-a-
   table call for a resolved trait method, is a design error.
