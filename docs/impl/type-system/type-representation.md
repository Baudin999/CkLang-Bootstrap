# Type representation and assignability

This doc defines what a *type* is inside the checker, how unions are normalized, and the **assignability relation** — the judgment `assignable(from, to)` that every other slice calls. It is the keystone: get this right and the rest of the type system is bookkeeping on top of it.

The governing decision, locked 2026-05-27: **CkLang has no general subtyping.** There is no lattice, no variance, no width or depth subtyping. There are exactly three narrow assignability relations, and everything else is nominal type identity. This is the AI-first and Go-speed commitments at the type level — a checker with no subtyping lattice is one whose every answer is a decidable lookup, predictable to a generating AI and fast to run per-function.

## The `Ty` representation

After name resolution, every type reference is a handle. The checker lifts handles into a `Ty` it can compare and instantiate:

| `Ty` | Spelled | Notes |
|---|---|---|
| Primitive | `Int`, `i64`, `Bool`, `Char`, `f64`, … | built-in scalars ([type_primitives.md](../../stdlib/type_primitives.md)) |
| `String` / `EmptyString` | `String`, `EmptyString` | the structurally-non-empty split ([types.md](../../types.md#the-string-and-emptystring-types)) |
| Nominal record | a `TypeId` + its type arguments | products; `record`, and each lowered `data` variant |
| Union | a **normalized set** of member `Ty`s | the `or` type; what a `data` group name denotes |
| Type variable | a `TypeVarId` | a generic parameter awaiting instantiation |
| `Fn(T₁, …, Tₙ) -> R` | a function type | lambdas and function references |
| `Nothing` | `Nothing` | the **stack-termination marker** — the type of an expression that does not return because it ends the actor's stack at that point ([types.md](../../types.md#the-nothing-type)) |
| `Unit` | `Unit` | the one-value type |

Two things this list does *not* contain, by the locked decisions:

- **No intersection (`and`) type.** `and` is constraint-only ([traits.md](../../traits.md#and-is-constraint-only-for-now)); it never produces a `Ty`.
- **No general existential / `dyn` type.** The single closed existential (`Error`-as-a-type) is a specific `Ty`, not a constructor open to any trait — see [traits-and-dispatch.md](traits-and-dispatch.md#closed-existentials).

## `data` is tagging, not a subtype lattice

A `data` declaration desugars to one nominal record per variant plus a union over them ([types.md](../../types.md#data-is-sugar-over-records--or-unions)):

```
data Maybe<T> { Some(T), None }

//  lowers to
record Maybe::Some<T> { 0: T }       // tag, threads T
record Maybe::None    { }            // tag, uses no T -> non-generic
Maybe<T> = Maybe::Some<T> or Maybe::None
```

The relation "a variant belongs to its union" is **tag membership in a closed, finite set** — not a point in a subtype lattice. The set of tags is fixed at the `data` declaration, so "is `X` a member of union `U`?" is a **set-lookup**, decidable without inference. And because [variants stay namespaced](../../types.md#projecting-a-type-member-tm), a tag names its own union in its path — `Maybe::None`'s union is readable as `Maybe` from the path alone, with no analysis.

This framing is the reason there is no variance to reason about. The classic variance question ("is `Maybe<Cat>` a `Maybe<Animal>`?") only arises in a lattice; in a tagging model the answer is simply **no, they are distinct closed sets** (`Maybe<Cat>` = `Some<Cat> or None`, `Maybe<Animal>` = `Some<Animal> or None` — different tag sets), and the membership lookup never crosses instantiations.

### Payload-free variants carry no type argument

`Maybe::None` uses no `T`, so it lowers to a **non-generic** record shared by every `Maybe<T>`. Consequences:

- A bare `Maybe::None` value has type `Maybe::None` — *not* `Maybe<?>`. `let x = Maybe::None;` needs no annotation and infers no `T`.
- `Maybe::None` is a member of `Maybe<Int>`, of `Maybe<String>`, of every `Maybe<_>`. It flows into any of them via **case 2 of `assignable`** (tag membership) — no inference, no checking-mode propagation, just the same one-step lookup every other variant-into-union case uses. `let m: Maybe<Int> = Maybe::None;` types because `assignable(Maybe::None, Maybe<Int>)` is true by tag membership; nothing is "pulled inward" from the `Maybe<Int>` slot.
- When tag-membership cannot pin a `T` because the slot is itself generic-open (`fn use_any<T>(m: Maybe<T>)` called with `Maybe::None`), the value site pins via [turbofish](inference.md#turbofish-the-universal-explicit-pin): `Maybe::None::<Int>`. There is no implicit "infer T from somewhere else" mechanism.
- The `is` predicate reads off membership: `Maybe::None is Maybe<_>` is `true`; `Maybe::None is Maybe<Int>` is `true`; `Maybe::Some<Int> is Maybe<String>` is `false` (distinct tag sets); `Int is Maybe<_>` is `false`.

## Union normalization

A union `Ty` is held as a **set**, canonicalized so that two spellings of the same union compare equal in one step:

1. **Flatten.** `(A or B) or C` ≡ `A or B or C`. Nested unions dissolve.
2. **Deduplicate.** `A or A` ≡ `A`.
3. **Order-insensitive.** `A or B` ≡ `B or A`. Stored sorted by a stable key (interned `TypeId`).
4. **Singletons collapse.** A one-member union *is* that member; `A or` nothing-else ≡ `A`.
5. **`Nothing` is absorbed.** `A or Nothing` ≡ `A` — adding the uninhabited type to a union adds no inhabitant.

Normalization runs at construction, so the checker never compares unions structurally member-by-member at use sites. `String or EmptyString` and `EmptyString or String` are the same `Ty`.

## The assignability relation

`assignable(from, to)` answers "may a value of type `from` be used where `to` is expected?" — at every assignment, argument, and return. It is the *whole* of CkLang's "subtyping," and it is the disjunction of four cases. There is nothing else.

1. **Identity.** `from` and `to` are the same `Ty` (same primitive, or same nominal `TypeId` with **identical** type arguments — invariant). `List<Cat>` is assignable to `List<Cat>`, never to `List<Animal>`.
2. **Tag membership into a union.** `to` is a union and `from` is one of its members (a tag, or a sub-union whose members are all members of `to`). `Maybe::None` → `Maybe<Int>` ✓. `Cat` → `Cat or Dog` ✓. `(Cat or Dog)` → `Cat or Dog or Fish` ✓ (every member of the left is a member of the right).
3. **`Nothing` into anything.** `from` is `Nothing`. The expression terminates the actor's stack on that branch, so control never reaches the use site to demand a value of the expected type — case 3 makes a `match` arm ending in `Panic::raise` type-check against any arm's type ([types.md](../../types.md#the-nothing-type)).
4. **The `String` / `EmptyString` membership.** `EmptyString` and `String` are members of the union `String or EmptyString`; the concat/slice result narrowing is the locked table in [types.md](../../types.md#operators-across-the-split). This is case 2 specialized to the built-in text split, called out because it is the one the standard library leans on most.

Everything outside these four is **not assignable** and is a compile error (`E07xx`, registered per slice). In particular:

- **No width subtyping.** A `Wide` with all of `Public`'s fields is not assignable to `Public`. Use [`with` projection](../../records.md#projection--with-from-a-value): `Public {} with wide`.
- **No variance.** `List<Cat>` is not assignable to `List<Animal>` even though `Cat` is assignable to `Animal` when `Animal` is a union containing `Cat`. Containers are invariant in their type arguments.
- **No numeric coercion.** `i32` is not assignable to `i64`; the cast is explicit ([type_primitives.md](../../stdlib/type_primitives.md), spelling pending).

### Widening is one-directional and lives at the assignment boundary

Tag membership (case 2) is *widening*: a value flows **up** from a tag to its union at the assignment boundary — `let x: Maybe<Int> = Maybe::None;`, a return statement, an argument-vs-parameter assertion. The check is the disjunction in [`assignable`](#the-assignability-relation); there is no "checking-mode walk" that pulls types inward to make a body synthesize differently. The synth produces the tag's type; the boundary tests membership; either it passes or it fails.

There is no path **down** from a union to a tag except `match` / `Assert::guard` narrowing ([errors-and-narrowing.md](errors-and-narrowing.md)). And widening never chains into auto-propagation: a returned error widening into a local `or`-union is assignment, not the `?`-style float-up that [errors.md](../../errors.md) forbids — propagation is always an explicit re-return in a `match` arm.

## Numeric types and literals

- **`Int` and `Float` are the defaults.** A bare integer literal always synthesizes to `Int` (`let x = 42` ⇒ `x : Int`); a bare floating-point literal always synthesizes to `F64`. There is **no width-narrowing-as-inference**: the surrounding context cannot reach into the literal to pin a different width. The locked synthesis-only inference ([inference.md](inference.md#the-one-mode)) makes this explicit.
- **Fixed widths via the letter-form coercion.** To produce a fixed-width value, the user writes `expr::Type` at the literal site: `8::u8`, `42::i32`, `3.14::f32` (`plan_values_02.md` §1b — spelled `::T`, no angle brackets; this is a *coercion*, not the bracketed `::<T>` **specialization** turbofish used at generic calls, variant refs, and empty literals — [inference.md](inference.md#turbofish-the-universal-explicit-pin) covers both forms and where each applies). A range-check fires when the literal value cannot represent the ascribed width (`300::u8` — diagnostic code lands with the first numeric-turbofish fixture).
- **Arithmetic result types are computed here; overflow is not checked here.** `a + b` on `i64` has type `i64`. Whether the addition *overflows* is a [runtime trap](README.md#the-deferred-walls) (raises an `IntegerOverflow` — ordinary `data IntegerOverflow composes Error`), not a typing question. The checker assigns the result type and moves on.

## Worked examples

```
data Shape { Circle(f64), Square(f64) }
record Cat  { name: String }
record Dog  { name: String }
Animal = Cat or Dog

let s: Shape   = Shape::Circle(1.0);   // tag membership (case 2)
let a: Animal  = Cat { name: "Tom" };  // tag membership into a 2-member union
let n: Animal  = Maybe::None;          // ERROR: None is not a tag of Animal
let w: Cat     = Dog { name: "Rex" };  // ERROR: distinct nominal records (case 1 fails)

let xs: List<Cat>    = [Cat { name: "a" }];
let ys: List<Animal> = xs;             // ERROR: invariant — List<Cat> != List<Animal>

let m: Maybe<Int> = Maybe::None;       // None flows in; T = Int from the expected type
let k             = Maybe::None;       // OK: k : Maybe::None (no T needed standalone)
```

## Open sub-questions

- **Recursive-type assignability.** `data Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>) }` is nominal and finite-tag, so membership terminates; confirm the instantiation cache keys correctly on `Tree<Int>` vs `Tree<String>` without infinite expansion. (Mechanics, not a design fork.)
- **`Ord` lowering.** `<` / `<=` need a comparison contract; `Equals`/`Hash` auto-derive is locked but the comparison trait is pending ([traits.md](../../traits.md#auto-derive-rules)).
- **Float `==`.** Allowed, banned, or a lint — open ([type_primitives.md](../../stdlib/type_primitives.md)). Affects whether `f64` participates in case-1 identity at `==` sites.
