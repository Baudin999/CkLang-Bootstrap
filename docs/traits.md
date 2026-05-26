# Traits

Traits are type-class-style behavior contracts: a named bundle of function signatures that a type can implement. They are the language's mechanism for compile-time polymorphism — "any type that satisfies trait T can be used here."

Traits are not classes. They carry no state. They are not inherited. A trait is a *predicate over types* — "does T implement this?"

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

The body contains **only** signatures. No default method bodies, no associated types, no associated constants. Every implementation spells out every method.

Trait type parameters are ordinary generic names like any other. There is no privileged `Self` keyword — multi-parameter traits make a "Self is the first one" convention a half-rule, and a magic `Self` keyword would be exactly the context-dependent meaning the four-symbol grammar refuses. Pick whatever letter reads best (`T`, `It`, `Item`, …) and use it consistently inside the declaration.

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

Single-parameter and multi-parameter impls use the same grammar rule. Picking one form over two is the uniformity choice: every impl in the codebase greps the same way, the parser has one production for it, and there's no "is this an `on` form or a `<T>` form?" branch in any downstream stage (locked 2026-05-21 per `todo.md` #4).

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

Records declare their trait participation with the `traits` keyword:

```
record Point traits Show, Equals, Hash {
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
