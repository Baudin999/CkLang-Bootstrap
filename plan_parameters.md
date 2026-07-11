# plan_parameters.md — the named lowercase parameter: types carry value components

This settles the model where a **type carries value components** — the load-bearing
unification behind bounded collections, `String` sizing, `while<N>`, and type-level
size arithmetic. It exists because the recurring confusion is *"where is the line
between types and values?"* — and CkLang's answer is deliberate: it puts a value on
**both** sides with **one** declaration, and the line is drawn by **which form you
pick**, not by the value's nature.

Locked 2026-05-29 (the named-lowercase-parameter mechanism —
[docs/types.md](docs/types.md) "How the bound is enforced", [docs/traits.md](docs/traits.md)
"Body fields and parameter fields"). This leaf states the law once and carries **every
worked example** so it is never re-derived. When the code disagrees, the code is wrong.

Depends on: **coherence** (`plan_coherence.md`) — a generic impl over a parameter is
selected by the constructor key with the parameter *wildcarded* (§5); and the
**const-eval fork** (`plan_literals.md` §3 / `from_literal`, OQ#25) — parameter
arithmetic in a result type is const-evaluated (§4). Consumed by: **traits**
(`plan_traits.md` — `Concat`, `Sized`), **values** (`plan_values_02.md` — the value
types), **operators** (the size-arithmetic operators run at const-eval time).

It is not a log. It is the law, stated once.

## 0. The one principle — one lowercase parameter, two simultaneous roles

A **lowercase parameter** on a `newtype`, `record`, or `trait` declaration is **both,
at once** (`docs/types.md` "named lowercase parameter", locked 2026-05-29):

1. A **type-level slot** — filled at instantiation, **part of type identity**:
   `X<12>` ≠ `X<13>` are distinct types.
2. A **value-level field** — every value of the type carries a **readable field** of
   the same name.

```ck
type Size = u16

newtype String<size: Size>          // s.size : Size — a type-level slot AND readable on every value
newtype List<T, size: Size>         // xs.size : Size ; List<Int, 12> ≠ List<Int, 13> as types
newtype Role<tag: String<12>>       // r.tag : String<12> — the parameter is itself a value type
```

This is why *"the line between types and values blurs"* — **it is supposed to.** The
same value names a type *and* inhabits it. The blur is the **feature** (one mechanism,
both roles), not a gap to close. There is no separate "const generic" system and no
phantom-vs-real split: it is one named parameter wearing two hats.

## 1. The two forms — parameter vs body field — and the rule that chooses

The counterpart of a parameter is an ordinary **body field**. Same value, opposite
job (`docs/traits.md`):

| Form | Example | Type identity? | Set when? |
|---|---|---|---|
| **Parameter field** | `newtype String<size: Size>`, `trait Sized<size: Size>` | **yes** — `<12>` ≠ `<13>` | pinned at instantiation (compile time) |
| **Body field** | `record Car { passengers: u8 }`, `trait Identified { id: u64 }` | **no** — one type | at runtime construction |

Every example of the choice, spelled so we never forget:

```ck
// ── PARAMETER FORM — distinct values are DISTINCT TYPES (the value sizes/bounds something) ──
newtype String<size: Size>              // String<5> ≠ String<8>
newtype List<T, size: Size>             // List<Int, 12> ≠ List<Int, 13>
record  Car<passengers: u8> { }         // Car<4> ≠ Car<5> — 256 DISTINCT Car types, .passengers readable
while<depth: u16> cond { }              // the loop's bound is a type-level parameter of the CONSTRUCT
fn rec<depth: u16> f( ) = …             // recursion depth, same mechanism on a fn

// ── BODY FIELD — ONE type, the value varies at RUNTIME ──
record  Car { passengers: u8 }          // ONE Car type; c.passengers set at construction
trait   Identified { id: u64 }          // every Identified value has a runtime .id
```

**The rule** (`docs/traits.md`): pick the **parameter form** when distinct values
**must** mean distinct types — a bound the compiler sizes memory from, or a tag the
type identity must carry. Pick the **body field** when the value is per-instance
runtime data. `Car<passengers>` and `record Car { passengers }` are **both legal and
mean different things**: the first is 256 types (use it only if occupancy must be
compile-time — rare); the second is one type with runtime occupancy (the normal car).
A collection's capacity **must** be compile-time (to ring-fence the region,
`plan_actor.md` §1a), so it is the parameter form.

## 2. The parameter is ANY value type — not just `Size`

`Size = u16` is **one instance**. A parameter's declared type can be any value type:

```ck
newtype String<size: Size>          // a u16
record  Car<passengers: u8>         // a u8
while<depth: u16>                   // a u16
newtype Role<tag: String<12>>       // a String<12> — a bounded value type as a parameter
```

So this is **not a "size system"** — it is the general *"types carry value
components."* `Size` reads better than `u16` at collection sites and caps every bound
at 65 535 (a real bounded-everything limit), but nothing here is `Size`-specific.

## 3. Type identity — invariant, widen/narrow explicit

`List<Int, 12>` and `List<Int, 13>` are **distinct types** (invariant generics,
`docs/types.md`). Widening or narrowing is **explicit** — an explicit copy/projection
or the coercion turbofish — never an implicit reshape (the same strict-in law as
`plan_values_02.md` §1a). A `String<5>` does not silently become a `String<8>`.

## 4. Const-parameterised parameters + parameter arithmetic (OQ#25 — the named follow-up)

Today the compiler accepts only **literal** parameter arguments (`docs/types.md`:
"accepts only literal size arguments today"). Two lifts, **both open-questions #25**:

1. **const-parameterised** — an impl/fn generic *over* the parameter, not literal-pinned
   (`<sa: Size>`), so one impl covers every value.
2. **arithmetic in a result-type parameter** — `String<sa + sb>`, `List<T, 2*n>`.

The whole reason this matters — `String`/`List` concat, in target form:

```ck
impl Concat<String<sa>, String<sb>, String<sa + sb>>    { … }   // family pinned; size arithmetic explicit
impl Concat<List<T, sa>, List<T, sb>, List<T, sa + sb>> { … }
```

`sa + sb` is **not a new type-arithmetic system** — it is the **ordinary
`Add<u16, u16, u16>` impl** (`Prelude.ck`), **const-evaluated** at flatten time. It is
**bounded**: `sa + sb > 65 535` (`Size`'s max) is a **compile error at the
instantiation site** — bounded-everything paying out at the type level. The result is
**exact in the type** (`String<5>`); `2^k` rounding is the **allocator's physical
carve only** (`Alloc.ck`), never the type bound (`plan_values_02.md` §2: a computed
bound is taken verbatim; `2^k` bucketing applies only to *unannotated literals*).

**Gate:** this is the **const-eval fork** — the *same* engine that folds
`$1,000.50 → iconst` (`plan_literals.md` §3 / `from_literal`) evaluates `sa + sb`.
Nothing here needs a Rust arm or a floor leaf; it is const-eval of existing CkLang
impls. Until that fork lands, size arguments stay literal-only.

## 5. Generic impls over a parameter — how coherence selects them

A generic impl (`Concat<String<sa>, …>`) is **one** impl covering **all** sizes.
Coherence selects it by the **head constructor** plus each position's **concrete**
arguments; positions that are impl-generic parameters are **wildcards** the impl binds:

- `Add<Money<USD>, Money<USD>, …>` — `USD` is a **concrete tag** → **in** the key
  (that is why `USD` and `EUR` are distinct impls).
- `Concat<String<sa>, String<sb>, …>` — `sa`/`sb` are **impl-generic parameters** →
  **wildcard**; the key is `(Concat, [String, String])`.

A call `String<2> ++ String<3>` matches the constructor + concrete-tag positions and
**captures** the parameters (`sa = 2`, `sb = 3`); flattening then const-evaluates the
result (`String<5>`). Still **one impl per pattern, no backtracking solver** — but the
key is *constructor + concrete tags*, not fully-applied TypeIds. This is the
generic-impl extension in `plan_coherence.md` §1b, and it is the **same matching
`List`/`Map`/`Set` generic impls already require** — Concat just adds a *computed*
argument on top.

## 6. `Sized` / `Collection` — the trait abstraction over "carries a `Size` parameter"

The parameter form, expressed as a trait so bounds can range over it:

```ck
trait Sized<T, size: Size> { fn size_of(c: T) -> Size }          // the parameter as a trait; size_of = the value-field role
trait Collection<T, size: Size> composes Sized<T, size> {        // + the live count
   fn len(c: T) -> usize                                         // always ≤ size
}
```

`String` composes `Sized<String, size>`; `List`/`Map`/`Set` compose `Collection`
(which composes `Sized`). The bound `where T is Sized<n>` extracts a value's size
generically — `n` binds the parameter, exactly as `T is Show` ≡ `Show<T>`. So generic
code can size any bounded value without knowing its type.

## 7. Why this underpins bounded-everything

The bound is a **compile-time** parameter — that is precisely what lets the ring-fence
**size the region from the types** (`plan_actor.md` §1a:
`Σ sizeof(state field) + …`). A runtime-only field could not be summed into a
compile-time memory bound. So the parameter form is not a convenience; it is
**load-bearing** for the no-heap, no-GC, no-borrow memory model — the reason a
`String<N>` can live in a fenced region carved by pure offset arithmetic
(`Alloc.ck`).

## 8. Locks and gates

1. **Named lowercase parameter = type-slot + value-field, one declaration** (locked
   2026-05-29). Not two mechanisms — one, wearing both hats.
2. **Parameter form vs body field is the programmer's choice by syntax** (`<…>` vs a
   body field). The compiler adds **no per-type arm** — a parameterized type lowers by
   the generic value-type law (`plan_values_02.md` §4a), never a `resolve == "Name"`
   probe.
3. **Type identity is invariant**; widen/narrow is explicit (§3).
4. **const-parameterised sizes + result-type arithmetic are const-eval of ordinary
   impls**, GATED on OQ#25 / the `from_literal` const-eval fork (§4). No new floor
   leaf, no Rust arm.
5. **Generic impls over a parameter select by constructor + concrete tags; parameter
   positions wildcard** (§5, `plan_coherence.md` §1a). A per-value coherence row for a
   generic parameter (256 rows for `Car<passengers>`) is the wrong model — one generic
   impl, the parameter captured.
6. **Arch-test (error-level):** a parameterized type (`String<N>`, `List<T,N>`,
   `Car<p>`) reaching machine code through a name-keyed arm rather than the generic
   value-type law is a build failure — the parameter is data in the declaration, never
   compiler-known-by-name.
