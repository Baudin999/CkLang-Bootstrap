# Problem class: a type parameter is never stamped with its argument

**Cells: 3** (plus two reached from other classes)

Monomorphization exists — `twice::<A>(…)` picks an impl, `Money::<USD>(…)`
picks a tag. What is missing is the **stamp**: the pass that substitutes a
concrete argument for a type or size parameter and gives the result a frame
plan. Three cells probe it directly, and two more (`list_fn_reduce`'s
accumulator, `receive_generic_message_type`'s message) reach the same wall from
elsewhere.

## The mechanism

Three positions where a parameter goes unsubstituted:

1. **A call to a size-generic `fn`.** Nothing substitutes the literal bound for
   `n` at the call site, so the caller's footprint is unknown.
2. **A free size parameter in an impl METHOD signature.** LC6 refuses with
   `NoInstantiation` — the impl HEAD may be size-generic (that is what makes
   one impl serve every bound), but repeating the parameter on the method does
   not lower.
3. **A bounded generic whose body dispatches on the type variable.** The two
   mechanisms — generics and trait dispatch — type-check together and have no
   composed lowering.

Position 2 is not a guess: `List.ck:90-97` documents it as a live constraint
the library codes around.

## The cells

| cell | observed | position |
|---|---|---|
| `const_generic_fn_call` | `codegen: Unsupported` | 1 — the call site |
| `impl_method_signature_size_param` | `monomorphize: NoInstantiation` | 2 — the method signature |
| `bounded_generic_dispatch_does_not_lower` | `codegen: Unsupported` | 3 — generics × dispatch |

Related, filed elsewhere: `list_fn_reduce` (`lower: MutLocalShape` on
`let mut acc: Acc`, see `problem_closures.md`) and
`receive_generic_message_type` (`codegen: Backend`, see
`problem_actor_desugar.md`).

## Worked examples

### 1. Calling a size-generic function

```ck
mod Main

fn total<n: Size>(xs: List<Int, n>) -> Int {
  xs[0]
}

fn main() -> Int {
  let xs: List<Int, 3> = [42, 1, 2];
  total(xs)                        // codegen: Unsupported
}
```

`n` is `3` at this call and nothing writes it down. A bound is a TYPE-level
fact — `List<Int, 3>` and `List<Int, 8>` are the same two words at run time —
but the stamp is what lets the callee's frame be priced, and there is no stamp.

Valid, intended CkLang. The whole stdlib `List` module is written size-generic;
this cell is the reason none of it can be called through its own spelling.

### 2. The impl method signature — documented as a live constraint

```ck
mod Main

trait Counter<C> {
  fn count(c: C) -> usize
}

impl Counter<List<Int, n>> {
  fn count(c: List<Int, n>) -> usize = c.value.len   // monomorphize: NoInstantiation
}

fn main() -> Int {
  let xs: List<Int, 8> = [40, 2, 7];
  Counter::count(xs)::Int
}
```

`List.ck:90-97` codes around exactly this, and says so:

> The impl HEAD stays size-generic — it is what makes one impl serve every
> bound — while the METHOD SIGNATURE names only the runtime shape. Repeating
> the size parameter here is what does not lower
> (`impl_method_signature_size_param`), and a bare head conforms to the trait by
> the documented rule: nominal type arguments are compared pairwise only when
> BOTH sides carry them.

So the library writes `fn len(c: List) -> usize`, not `fn len(c: List<Int, n>)`.
The workaround is real and it works — which is why this cell is low urgency,
and also why it is a trap: the language permits a spelling that silently forces
every library author into the other one.

### 3. Generics × dispatch

```ck
mod Main

newtype A = Int
newtype B = Int

trait Tag<T> {
  fn tag(t: T) -> Int
}

impl Tag<A> { fn tag(t: A) -> Int = 40 }
impl Tag<B> { fn tag(t: B) -> Int = 2 }

fn twice<T>(x: T) -> Int where T is Tag = Tag::tag(x)

fn main() -> Int = twice::<A>(A(1)) + twice::<B>(B(1))
```

`plan_coherence.md` §5 names this the composed form — "a bounded generic uses
BOTH, orthogonally". Both halves work alone: an unbounded generic lowers, and
trait dispatch on a concrete type lowers. Composed, they type-check and then
have no lowering. The two mechanisms do not yet compose in the back half.

## What one fix clears

**Land the stamp: substitute a concrete argument for a type/size parameter at
the instantiation site and give the result a frame plan.**

This is one feature with a long reach. Directly it is three cells. Indirectly:

- `list_fn_reduce`'s `let mut acc: Acc` becomes a `let mut` at a KNOWN type,
  which `mut_lower.rs` already handles for `Int` — so the fold stops failing at
  `MutLocalShape`.
- `receive_generic_message_type` gets a frame plan for its message.
- Every size-generic stdlib function becomes callable through its written
  signature instead of through the bare-head workaround.

## Fix order inside the class

1. **`const_generic_fn_call`** — the plainest probe of the stamp, with no trait
   dispatch and no impl conformance in the way. Fix here.
2. **`bounded_generic_dispatch_does_not_lower`** — composes the stamp with
   dispatch. Second, because it needs 1.
3. **`impl_method_signature_size_param`** — lowest urgency in the class, since
   the library has a working workaround and the workaround is the *better*
   spelling by `List.ck`'s own argument. Fix it to close the trap, not to
   unblock anything.
