# Traits

Traits are type-class-style behavior contracts: a named bundle of function signatures that a type can implement. They are the language's mechanism for compile-time polymorphism — "any type that satisfies trait T can be used here."

Traits are not classes. They are not inherited, and they hold no state of their own — but a trait *may* contribute fields to the values of every type that implements it (see [Trait fields](#trait-fields)), the way a Scala trait's `val` is inherited by the type that mixes it in. A trait is still a *predicate over types* — "does T implement this?" — plus, where it declares fields, a promise about what every implementing value carries.

## Declaration

A trait is parameterized over the types it constrains, and its body holds only function signatures.

```
trait Show<T> {
  fn show(t: T) -> String
}

trait Equals<T> {
  fn equals(t: T, other: T) -> Bool
}

trait Iter<It, Item> {
  fn next(it: It) -> Option<Item>
  fn empty()      -> It
}
```

The body contains function signatures and, optionally, **field declarations** (see [Trait fields](#trait-fields)). It has no default method bodies, no associated types, and no associated constants. Every implementation spells out every method.

Trait type parameters are ordinary generic names like any other. There is no privileged `Self` keyword — multi-parameter traits make a "Self is the first one" convention a half-rule, and a magic `Self` keyword would be exactly the context-dependent meaning the four-symbol grammar refuses. Pick whatever letter reads best (`T`, `It`, `Item`, …) and use it consistently inside the declaration.

## Trait fields

A trait body may declare **fields**, not only method signatures. This is a general feature — the Scala-trait / Swift-protocol-property style — and it is how a trait contributes data to every value of an implementing type:

```
trait Identified  { id: u64 }
trait Timestamped { at: Instant }
```

A field is either **required** or **provided**:

- **No default → required.** The implementor must supply a value at construction. `trait Identified { id: u64 }` means every implementing value carries an `id` that its constructor sets.
- **A default → provided.** The trait fills it. For an ordinary user trait the default is a normal expression; for the built-in `Error` trait (only), "provided" means *the system supplies it* — the compiler or runtime fills the field and no constructor ever writes it (see [stdlib/type_err.md](stdlib/type_err.md)).

Contributed fields are read as plain value members on the implementing value (`v.id`, `e.hint`) with `.`, like any declared field.

A field-only trait such as `Error` declares **no type parameter** — there are no method signatures to range a `T` over; the `composes` clause alone ties it to each implementing type.

### Named lowercase parameters — fields with type identity

A lowercase parameter on a trait declaration (or on a `newtype` / `record`) contributes a field of the same name to every value of an implementing type — and, unlike a body field, **participates in type identity** (locked 2026-05-29):

```
type Size = u16

trait Sized<T, size: Size> {               // every implementing value carries `c.size : Size`
  fn size_of(c: T) -> Size                 //   and Sized<_, 12> ≠ Sized<_, 13> as bounds
}

newtype String<size: Size>                 // every String value carries `s.size : Size`
newtype Role<tag: String<12>>              // every Role value carries `r.tag : String<12>`
```

Body fields and parameter fields are different jobs:

| Form          | Example                              | Type identity? | Set when?                |
|---------------|--------------------------------------|----------------|--------------------------|
| Body field    | `trait Identified { id: u64 }`       | no             | at runtime construction  |
| Parameter field | `trait Sized<size: Size>`          | yes            | pinned at instantiation  |

So `trait Identified { id: u64 }` and `trait Sized<size: Size>` do *not* overlap — pick the body form when the value is set per instance and the trait should NOT split by value; pick the parameter form when distinct values mean distinct types (a `List<Int, 12>` and a `List<Int, 13>` are not interchangeable). For the bounded-collection contract built on this, see [types.md · How the bound is enforced — named lowercase parameter](types.md#how-the-bound-is-enforced--named-lowercase-parameter).

### How a type takes a trait's fields — `composes`, not inheritance

A type opts in with the same `composes` clause it uses for behavior:

```
record Event composes Timestamped { name: String }   // Event values also carry `at: Instant`
```

The `composes Timestamped` clause **is** the whole mechanism. It contributes the field mixin-style — the way a Scala trait's `val` is inherited by the class that mixes it in. It is **not** inheritance (`extends` does not exist; CkLang has no classes) and **not** `with` (which is value-level copy-override on an existing record — see [records.md](records.md#update)). The field lives on the implementing *value*; the trait itself holds no state.

### Field contribution is monomorphized

Used as a bound on a generic, a contributed field is a direct field access per concrete type — no vtable, no boxing, no envelope:

```
fn describe<E>(e: E) -> String where E is Error { e.hint }
```

At each concrete `E`, `e.hint` compiles to a plain field load. The [strict orphan rule](#strict-orphan-rule) is unchanged: one `(Trait, Type)` impl per project.

The built-in `Error` trait is the canonical user of trait fields — it contributes `hint`, `site`, `stacktrace`, and `cause` to every error value. See [stdlib/type_err.md](stdlib/type_err.md) for its definition and [errors.md](errors.md) for how errors flow. (`Error` used as a *type* rather than a *bound* — the `cause` field, a wildcard `catch`, a meta payload — is existential; you recover the concrete error by matching on its type, which then exposes that type's own fields. See [stdlib/type_err.md](stdlib/type_err.md#the-error-trait).)

### Traits are bounds, not types

A trait names a *bound* (`where T is Show`), not a type. There is no general `dyn Trait` — you cannot declare `x: Show` and get "some value that implements `Show`." For runtime polymorphism over your own types, declare a `data` sum and `match` it; that closed-set tagging is the language's one runtime-polymorphism idiom (locked 2026-05-27).

Trait names only appear in three positions (locked 2026-05-29):

- `composes` clauses (`record Point composes Show`),
- generic bounds (`<T: Identified>`, `where T is Identified`),
- `is` / `is not` predicates (`u is Identified`).

A trait name in a value-position type annotation — `let i: Identified = u`, `fn f(x: Identified)` — is a hard parse / type error with its own diagnostic. Admitting it would quietly import subtyping under the [no-subtyping lock](impl/type-system/type-representation.md#the-assignability-relation); the diagnostic is the way that lock stays honest.

The single exception is the built-in **`Error`** (and the `MetaEvent` / `TaggedValue` payloads that carry arbitrary values): `Error`-as-a-type is a *closed existential*, recovered by matching on the concrete type. It is reserved — user traits do not become types. The reasoning is the [closed-modules](principles.md#closed-modules) one: a general `dyn Trait` reintroduces vtables and a boxing scheme that fights actor-local arenas, and gives the AI two ways ("a value that does X") to say what one — `data` + `match` — already says. The typing rules and the closed-existential representation boundary are in [impl/type-system/traits-and-dispatch.md](impl/type-system/traits-and-dispatch.md#closed-existentials).

## Implementation

One form. Every impl binds the trait's type parameters to concrete types in a `<...>` argument list.

```
impl Show<Point> {
  fn show(p: Point) -> String {
    "x: " + p.x + ", y: " + p.y           // implicit return
  }
}

impl Iter<MyIterator, u32> {
  fn next(it: MyIterator) -> Option<u32> { ... }
  fn empty() -> MyIterator { ... }
}

impl Convert<String, u64> {
  fn convert(s: String) -> u64 { ... }
}
```

The shape is always `impl Trait<TypeArgs> { FnDecl* }`. No `on` keyword, no privileged `self` — every parameter in every method is explicit. The impl body's method signatures mirror the trait's signatures with type parameters substituted for concrete types.

Single-parameter and multi-parameter impls use the same grammar rule. Picking one form over two is the uniformity choice: every impl in the codebase greps the same way, the parser has one production for it, and there's no "is this an `on` form or a `<T>` form?" branch in any downstream stage (locked 2026-05-21 per [open questions](open-questions.md)).

## Strict orphan rule

A given `(Trait, Type)` pair can be implemented **exactly once** in the entire project. No overrides, no shadowing, no "later impl wins." If a third-party library has `impl Show<String>`, your project cannot have one too.

If you need different behavior for a type you don't own, wrap it in a newtype:

```
record QuotedString { value: String }

impl Show<QuotedString> {
  fn show(q: QuotedString) -> String {
    "\"" + q.value + "\""
  }
}
```

This is stricter than Rust's per-crate orphan rule. The motivation: AI-generated code is easier to reason about when "where does this behavior come from?" has exactly one answer, ever.

## Records and traits

Records declare their trait participation with the `composes` keyword:

```
record Point composes Show, Equals, Hash {
  x: u64,
  y: u64,
}
```

This declares that `Point` implements `Show`, `Equals`, and `Hash`. The compiler auto-derives where it can; explicit `impl` blocks fill in the rest.

### Auto-derive rules

| Trait | Auto-derived? | Default behavior |
|---|---|---|
| `Equals` | yes | field-by-field equality |
| `Hash` | yes | field-by-field hash combine |
| `Show` | no | formatting choices matter; explicit `impl` required |
| `Ord` | no | lexicographic-on-fields is rarely what you want |

The rule: auto-derive when exactly one reasonable behavior exists; require explicit `impl` otherwise. An explicit `impl` overrides an auto-derive when both are declared.

## Type constraints

Generic functions and types constrain their parameters using `is`, `is not`, `and`, `or`:

```
fn count<T>(it: T) -> u64 where T is Iter
fn parse<T>(s: String) -> T or ParseErr where T is FromStr and T is Default
fn merge<T>(xs: List<T>) -> T where (T is Show or T is Hash) and T is not Unit
```

The constraint operators:

| Operator | Meaning |
|---|---|
| `T is X` | T satisfies X (trait or concrete type) |
| `T is not X` | T does not satisfy X |
| `P and Q` | both predicates hold |
| `P or Q` | at least one predicate holds |
| `( ... )` | grouping |

`is` resolves at compile time. There is no runtime type-tag check — runtime branching by type happens via `match` on sum types.

### Negation and wildcards

`T is not List<T>` literally means "T is not the recursive type `T = List<T>`." For "T is not any list," use `_` as a wildcard:

```
where T is not List<_>                  // T is not a list of anything
```

`_` is the wildcard in type positions; it stands for "some type, don't care which."

### `and` is constraint-only for now

`or` lifts naturally to a type constructor for unions:

```
record Cell { value: Int or String }
fn parse(s: String) -> Int or ParseErr { ... }
```

`and` does **not** lift to an intersection-type constructor in v1. The same word is used for constraint conjunction (`T is Iter and T is Show`) but not for "the type Iter and Show." Reason: intersection types interact badly with inference and add real complexity. The decision is reversible later.

## Calling a trait function — the canonical form

A trait function is called by naming its trait: `Show::show(p)`. This is the canonical, always-available form, and the only one the language commits to first.

```
Show::show(p)                           // canonical — names the trait
```

The `::` path states exactly which trait the function comes from, so the [name resolver](impl/resolution/README.md) binds the call by name alone — no type information required. It also greps unambiguously: `Show::show` finds every call site, and a reader never has to infer which trait a call reaches. This is the same four-symbol-grammar reasoning that keeps `Foo::bar` (a path) distinct from `foo.bar` (a value member access).

## Method-call sugar — planned, added later

`p.show()` is *planned* syntactic sugar for `Show::show(p)`, landing once the type checker exists. Both forms compile to the same call:

```
p.show()                                // sugar — trait inferred from p's type
Show::show(p)                           // canonical — trait named explicitly
```

The sugar comes later, not first, because `p.show()` does **not** name the trait. Rewriting it requires knowing `p`'s type, then finding the unique in-scope trait that implements `show` for that type — type information the name resolver does not have. So the resolver handles only the canonical form: it emits an unresolved-method node and the type checker rewrites it to `T::show(p)` (the [method-call sugar deferred wall](impl/resolution/README.md#method-call-sugar)). Until that stage lands, write `Show::show(p)`.

The sugar never applies when resolution is ambiguous — more than one in-scope trait defines a matching `show` for `p`'s type — and there the canonical form is required regardless. With the strict orphan rule, ambiguity is rare.

## Trait vs effect

Traits are type-level behavior contracts (`Show`, `Iter`, `FromStr`) — they describe what a *type* can do. Effects (see [effects.md](effects.md)) are the language's mechanism for module-level service injection: when actor code needs a `Db`, a `Clock`, or an `Auth` provider, it declares the effect and the compile-time DI graph binds a provider.

What earlier drafts called *capabilities* is what the language now calls *effects* — the two concepts merged. Traits answer "what does this value support?"; effects answer "what services does this code use?". A type implementing a trait is independent of an actor binding an effect; they cooperate but live in different parts of the language.
