# 7. Traits, impls and coherence

A trait is a set of operations, and optionally a set of **fields** it
contributes. There is one impl syntax and one selection rule, and both are as
short as they look.

---

## `trait`

```ck
trait Add<A, B, R> {
   fn add(a: A, b: B) -> R
}

trait Sized<T, size: Size> {
   fn size_of(c: T) -> Size
}

trait Collection<T, size: Size> composes Sized<T, size> {
   fn len(c: T) -> usize
}
```

A trait body may hold method signatures, `const`s, and **fields**. The last one
is what makes `trait Error` a mixin rather than an interface
([chapter 8](08-errors.md)):

```ck
trait Error {
   hint:  String              // required — supplied by the author
   site:  SourceLoc           // provided — compiler-injected raise-site span
   cause: Error or NoCause    // provided — the in-scope handled error, else NoCause
}
```

Traits compose:

```ck
trait Collection<T, size: Size> composes Sized<T, size> { … }
```

---

## `impl` — one form, no `for`

```ck
impl Add<i8, i8, i8> { fn add(a: i8, b: i8) -> i8 = Floor::iadd::<i8>(a, b) }
```

**There is no `impl Trait for Type` anywhere in the language.** The implementing
type is a trait *parameter*, and that is the only spelling. It is the same
shape everywhere — `impl Literal<T>`, `impl Syntax<T>`, `impl Add<A, B, R>` —
so there is one form to learn and one to grep for.

*(DELIVERED.)* A complete round trip:

```ck
mod Main

trait Double<T> {
   fn twice(a: T) -> T
}

impl Double<Int> {
   fn twice(a: Int) -> Int = a * 2
}

fn main() -> Int = Double<Int>::twice(21)
```

Calls name the impl explicitly by its parameters, which is why the standard
library is written the way it is:

```ck
Add<f32, f32, f32>::add(Convert<i8, f32>::into(a), b)
```

An impl may also fill a trait `const`, with or without a type annotation.

---

## `composes` — trait participation for types

A `record`, a `data` and a `newtype` all carry the same clause:

```ck
record AssertViolation composes Error {}
data Refusal composes Error { Inexact, DividedByZero }
newtype List<T, size: Size> = (| position: usize, len: usize |)
   composes Collection<T, size>, Equals, Ord, Show, Concat
```

Names in a `composes` clause bind **unqualified**, resolved against the
compilation-global trait roster rather than per-module scope *(DELIVERED — cells
`composes_resolves_a_prelude_trait_unqualified`,
`composes_resolves_a_sibling_module_trait`)*. An unknown name refuses with
`E0753`.

A *qualified* name — `Prelude::Equals` — is not a spelling at all. The clause
grammar takes bare identifiers only, so the `::` is reported as `E0013`,
"unexpected token at top level." That is a known grammar gap, pinned by cell
`a_qualified_composes_trait_name_is_a_grammar_gap`, not a design position.

---

## Coherence: exactly one impl per operand pair

The selection key is the **ordered operand pair** `[A, B]`, and the language
guarantees exactly one impl per key. `R` is not part of the key — it is the
output that pair *determines*.

*(DELIVERED.)* A second impl for a key the prelude already holds is refused:

```ck
impl Add<i64, i64, i64> { fn add(a: i64, b: i64) -> i64 = a }
```

```
error[E0709]: `Add` is already implemented for `i64`
  note: first implementation here
```

An application cannot reclaim a prelude key. That is not politeness about
namespaces; it is what makes `a + b` mean one thing in a program you did not
write all of.

Coherence selects on the **static** type of the operands (cell
`coherence_selects_on_the_static_type`), and the key carries the concrete type
tag (cell `coherence_key_carries_the_concrete_type_tag`). There is no dynamic
dispatch to fall back to.

---

## Where the signedness split lives

This is the clearest example of Law 2 paying for itself.

`Add<i32,i32,i32>` and `Add<u32,u32,u32>` both call `Floor::iadd` — addition is
sign-blind on two's-complement words. `Div<i32,…>` calls `Floor::sdiv` while
`Div<u32,…>` calls `Floor::udiv`.

```ck
impl Div<i8,  i8,  i8>  { fn div(a: i8,  b: i8)  -> i8  = Floor::sdiv::<i8>(a, b) }
impl Div<u8,  u8,  u8>  { fn div(a: u8,  b: u8)  -> u8  = Floor::udiv::<u8>(a, b) }
```

The signedness split is **which impl was written**. It is not a tag the compiler
reads, not a branch in codegen, not a property of a type the backend consults.
One impl per row, one line each, and the entire numeric tower is auditable by
reading a file.

---

## Widening is an impl, not a rule

Cross-class arithmetic — an integer meeting a float — has no coercion. It goes
through an explicit `Convert` trait call, and the delegating impl is written
out:

```ck
impl Convert<i8, f32> { fn into(x: i8) -> f32 = Floor::fcvt_from_sint::<f32, i8>(x) }
impl Add<i8, f32, f32> { fn add(a: i8,  b: f32) -> f32 = Add<f32, f32, f32>::add(Convert<i8, f32>::into(a), b) }
impl Add<f32, i8, f32> { fn add(a: f32, b: i8)  -> f32 = Add<f32, f32, f32>::add(a, Convert<i8, f32>::into(b)) }
```

Both orders, because `[i8, f32]` and `[f32, i8]` are two keys. The narrow
operand reshapes, the homogeneous diagonal does the arithmetic, and the widening
appears in the source rather than in a promotion table nobody has read since
1989.

The full lattice is authored per pair the same way. The two `i8`/`f32` rows are
the exemplar, not a special case.

---

## `where … is` — bounding a type parameter

```ck
fn iadd<T>(a: T, b: T) -> T
   where T is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64

fn ireduce<From, To>(x: From) -> To
   where From is i8 or i16 or i32 or i64 or …
     and To   is i8 or i16 or i32 or i64 or …
```

Predicates are separated by `,` or by `and`. The bound itself is a type
expression, so it is an `or`-union — which is why the floor's constraints read
as the enumerated sets they are.

Two words, no symbols: this is the type algebra, and it never borrows `&&` or
`|`.

---

## What is not here

- **No inheritance.** A trait contributes fields and operations; it does not
  create a subtype.
- **No dynamic dispatch.** Every call is resolved statically by coherence.
- **No blanket impls over a bound.** An impl head names its implementing type.
  It may leave the element type open, `impl<T> Collection<List<T, n>, T>`, and
  the impl is then stamped once per element type the program uses, each copy
  at its element's stride *(DELIVERED — fixture
  `docs/examples/element_generic_impl`)*.
- **No orphan rules to memorize**, because there is no way to add a second impl
  for an existing key at all.

**Bounded generic dispatch** resolves in each stamp: inside `fn twice<T>(x:
T) where T is Tag`, the call `Tag::tag(x)` names no impl until `T` does, and
each stamped copy of `twice` calls its own type's impl *(DELIVERED — fixture
`docs/examples/bounded_generic_dispatch`, cell
`bounded_generic_dispatch_resolves_per_stamp`)*. A size-polymorphic `fn` is
spelled without a binder ([chapter 5](05-control.md)); the `<n: Size>`
spelling is `E0768`. See [chapter 16](16-gaps.md).

---

**Next:** [Errors](08-errors.md)
