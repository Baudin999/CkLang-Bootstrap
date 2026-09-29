# Problem class: a type parameter is never stamped with its argument

**Cells: 5** (plus two reached from other classes)

Monomorphization exists — `twice::<A>(…)` picks an impl, `Money::<USD>(…)`
picks a tag. What is missing is the **stamp**: the pass that substitutes a
concrete argument for a type or size parameter and gives the result a frame
plan. Three cells probe it directly, two ask a value for its bound, and two
more (`list_fn_reduce`'s accumulator, `receive_generic_message_type`'s message) reach the same wall from
elsewhere.

## The mechanism

Four positions where a parameter goes unsubstituted:

1. **A call to a size-generic `fn`.** Nothing substitutes the literal bound for
   `n` at the call site, so the caller's footprint is unknown.
2. **A free size parameter in an impl METHOD signature.** LC6 refuses with
   `NoInstantiation` — the impl HEAD may be size-generic (that is what makes
   one impl serve every bound), but repeating the parameter on the method does
   not lower.
3. **A bounded generic whose body dispatches on the type variable.** The two
   mechanisms — generics and trait dispatch — type-check together and have no
   composed lowering.
4. **A value asked for its own bound.** `xs.size` names the `size` argument of
   `xs`'s type. Since 2026-09-29 `xs.size` folds; the method `size_of` still does not.

Position 2 is not a guess: `List.ck:90-97` documents it as a live constraint
the library codes around.

## The cells

| cell | observed | position |
|---|---|---|
| `const_generic_fn_call` | `codegen: Unsupported` | 1 — the call site |
| `impl_method_signature_size_param` | `monomorphize: NoInstantiation` | 2 — the method signature |
| `bounded_generic_dispatch_does_not_lower` | `codegen: Unsupported` | 3 — generics × dispatch |
| `list_size_of_is_composed_but_never_implemented` | `typecheck: E0728` | 4 — the bound read off a value |
| `string_size_of_is_composed_but_never_implemented` | `typecheck: E0728` | 4 — the bound read off a value |

Both `size_of` cells joined on 2026-08-20 (`problems.md` §"Four cells left
Wave 0"). An impl body cannot write `= n`, because the head's binder is not in
the method's scope.

## Position 4, and the spelling that replaces `size_of`

The bound a value answers is spelled `xs.size`, not `xs.size_of()`. Q4
(`tests/corpus/types/Bounded.ck`) locked it on 2026-05-29: a lowercase trait
parameter is a field on every value of the type. `docs/05-control.md` carries
three rulings. Rulings 2 and 3 were delivered on 2026-09-29; ruling 1 is still
DESIGNED:

| fixture | today |
|---|---|
| `docs/examples/size_field_folds_on_a_sized_list` (`xs.size` on `List<Int, 8>`) | runs, 8 |
| `docs/examples/size_field_of_a_bound_free_param` (`xs: List<Int>`) | runs, 40 |
| `docs/examples/bare_list_param_takes_a_sized_list` | runs, 3 |
| `docs/examples/size_bound_does_not_parse` (`while<xs.size>`) | `E0125` |

The stamp is keyed by argument TYPE, as this section predicted, and needed no
binder: `ck_driver::compile::bound_templates` finds the fns that read a bound
off a bound-free parameter, and LC6 mints one copy per distinct argument type
beside its turbofish stamps (`compile::mono::stamps_for_body`). No size
variable in the signature, no argument-pins-a-binder rule, and no body-scope
entry for a binder. Its first user is `CkLang:tests/examples/calculator2`
(`Resolve.ck:79`).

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
