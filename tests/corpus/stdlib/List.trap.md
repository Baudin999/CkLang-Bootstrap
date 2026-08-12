# Traps — `List` (stdlib)

Declared gap between `List.ckh`/`List.ck` — the bounded-sequence library in
full intended CkLang — and today's unfinished compiler. Every claim below was
measured with a standalone probe against `ckc` — originally at `35e871cb`, and
re-measured after the `actors` merge for §3, the one section the merge moved;
nothing here is read off a doc. The per-function record is machine-checked in
`tests/capability/list_fn_*.cktest` (22 cells, one per public function) and is
the authority — this file is the narrative, the cells are the gate.

**No `Region`, no `Alloc`, no `Floor`.** The library is CkLang over the cons
pattern and nothing else. That was the constraint and it held: `grep -c
'Floor\|Alloc\|Region' List.ck` is 0.

## The headline — a list can be taken APART but not PUT TOGETHER

The single finding of this slice, and it is sharper than the error counts.
CkLang has **no way to construct a list from a head and a tail today**. Both
spellings were probed:

| spelling | position | result |
|---|---|---|
| `[v, ..rest]` | **pattern** (match arm) | parses, binds — the destructure works |
| `[v, ..rest]` | **expression** (literal) | **E0048** — "expected expression"; no spread form exists |
| `[v] ++ rest` | expression | **E0728** — "no method `concat` on type `List<…>`" |

So the library splits cleanly in two, and the split is not stylistic:

* **Consumers** — `len`, `is_empty`, `head`, `at`, `last`, `contains`,
  `index_of`, `reduce`, `find`, `all`, `any`, `sum`, `max`, `min` — are
  expressible. They only ever destructure.
* **Producers** — `tail`, `reverse`, `take`, `drop`, `concat`, `zip`, `map`,
  `filter` — cannot be written by any spelling, because each must build a
  result and there is no constructor. They are written here against `++`, which
  is the intended surface (`Concat` is in `List`'s `composes` clause,
  Types.ck:70) and is unimplemented.

`concat` is the one that makes the circularity plain: it exists to BE the
`Concat` impl for lists, and it cannot be written without `++`, which is that
impl. Nothing is wrong with the design — the operator simply has no body yet.

## 1 · Every call — E0706, with or without a turbofish (57 internal, 22 external)

```
error[E0706]: cannot determine type argument `n` for `len`
error[E0706]: cannot determine type argument `T` for `len`
```

One code per type parameter the call site cannot determine. Inference is
synthesis-only, so `n` is not recovered from the argument's type even though
the argument is literally a `List<Int, 8>`. The turbofish does not rescue it:
`List::tail::<Int, 8>(xs)` adds **E0708** on top (a value argument counts as
zero type arguments), the same pair `algorithms_BFS_trapped/trap.md` re-measured
for `fn offer<n: Size>`.

This is why the cells are so uniform — 17 read `typecheck: E0706, E0706`. It is
the first wall, and it stands in front of the three more interesting ones
(`list_param_index`, `list_cons_match_arm`, LC8) that no call gets far enough to
reach. **The bound-generic call is the load-bearing gap for this library**;
everything else is behind it.

## 2 · `rec<n>` does not parse — E0121

```
fn rec<n> len<T, n: Size>(xs: List<T, n>) -> usize
       ^ error[E0121]: expected an integer recursion-depth bound in `rec<…>`
```

The recursion bound wants a literal. For a stdlib function over `List<T, n>`
the coherent bound **is** `n` — the recursion cannot take more steps than the
list has slots, and `n` is as statically known as any literal, being a
type-level const parameter. Both are resolved at the same moment, so this reads
as a parser gap rather than a design choice.

`List.ck` therefore declares `rec<64>`, a fixed ceiling, and that is a
**placeholder, not a decision**: it is neither derived nor owner-ruled, and a
list bounded above 64 would raise `IterationBound::Exceeded` for no reason the
type system could explain. It is spelled this way so the module parses, because
a module that does not parse cannot carry per-function capability cells. When
`rec<n>` lands, every one of these becomes `rec<n>` and the ceiling disappears.

## 3 · The function type — settled, and NOT a trap

**Withdrawn.** This section used to record that docs/types.md:113's `f: Fn(A) -> B`
did not parse and that the generic `Fn<A, B>` was the accepted form. Both halves
are now false, and the second was never a design position — only what the parser
happened to accept.

The spelling is **structural**: `Fn(T, U) -> R`, arguments in parens, return
after the arrow (owner decision, 2026-08-12; `Types.ck`:68-88). Slice T12 added
that one production to `ck_parser::type_expr` because `Floor::tick`'s
`handler: Fn(Region, Int) -> Int` needed it. `Fn` is a keyword now, so `Fn<` is a
parse error — the old spelling is gone, not deprecated. `List.ckh`/`List.ck` were
converted wholesale; nothing here is waiting on a spelling.

**What the spelling does NOT unlock, and never will: calling through it.** A
function type may be **named at a boundary** and nothing else. Measured, not
read — `fn apply(g: Fn(Int) -> Int, x: Int) -> Int = g(x)` typechecks and then:

```
ckc: codegen failed: unsupported Floor IR form
```

That refusal is **by design, and permanent**. `plan_actor.md`:219-220 states the
lock in the owner's words: *"CkLang has no function pointers and no fn-typed
values (owner, 2026-07-09)"* — the only concurrency is actor-to-actor via
receivers, and intra-actor calls are ordinary direct calls. `plan_actor.md`:237
and :364 close it: **"No LC8 gate."**

So the six higher-order functions are **not blocked on closure conversion**, and
any statement that they are is wrong (this file made it; see §6). The
lock-compatible mechanism already exists and already ships: it is the one
`Floor::tick` uses. The callee is **statically known at the call site**, so it
specialises to a **direct call** — no pointer, no closure, no environment. What
`map`/`filter`/`reduce` need is that specialisation applied to a `Fn(..)`-typed
parameter, which is a lowering question about static call sites, not a runtime
representation question about function values.

Two cells pin the pair, and they stop at the same place for two different
reasons: `list_fn_type_spelling` (a LAMBDA argument — lambdas have no emission)
and `fn_type_param_names_a_handler` (a NAMED function argument — the
no-fn-pointer lock). `fn_type_as_record_field` pins the third face: `Ty::Fn` is
`unsizable(.., Opaque)`, so there is no word a program could park a function in,
which is what makes naming one at a boundary safe.

## 4 · `==` on a bound type parameter — E0728 ×2

```
error[E0728]: no method `equals` on type `?60`
```

`contains<T: Equals, …>` and `index_from` compare with `==`. The `Equals` bound
does not supply the method. Types.ck:57-59 already names the cause: the
behaviour traits live in `Prelude.ck`, so an unqualified `composes Equals` is
**silent** — a no-op until the operators slice injects the root traits into
unqualified scope (debt #14). Not a defect of this library; the same wall
`Types.ck` documents against itself.

## 5 · Empty-list literals need the pin — fixed, not trapped

`[]` in expression position is **E0713**: "empty list literal needs a turbofish
pin — write `[]::<T, N>`". Nine sites, all pinned in `List.ck`
(`[]::<Tuple<A, B>, a>` in `zip`, `[]::<B, n>` in `map`, …). Recorded here only
so the next reader does not re-derive it: the diagnostic is right, the rule is
right, and the source now obeys it.

## 6 · Acceptance — what "done" looks like

The library runs when all four land, and they are ordered by what blocks what:

1. **bound-generic calls resolve `n`** (E0706/E0708) — nothing else is reachable
   until this does;
2. **a list constructor exists** — either the expression-position `[v, ..rest]`
   or the `Concat` impl behind `++`; the eight producers are unwritable without
   one;
3. **the cons pattern lowers** (`list_cons_match_arm` — `UnsupportedMatch`) and
   **a list crosses a `fn` boundary** (`list_param_index` — codegen
   `Unsupported`);
4. **static specialisation of a `Fn(..)`-typed parameter** for the six
   higher-order functions — the callee is known at the call site, so it becomes
   a direct call.

Item 4 previously read "**LC8 closure conversion**". **That was wrong**, and it
is corrected rather than quietly edited because the error had a direction: it
pointed the next reader at a feature the project has ruled OUT. There is no LC8
gate (`plan_actor.md`:237, :364) and there are no fn-typed values
(`plan_actor.md`:219-220, owner, 2026-07-09). §3 above carries the full
correction; the short form is that `map`/`filter`/`reduce` need the `Floor::tick`
mechanism — a statically-known callee lowered to a direct call — not a closure
representation.

Ratchet: each landing flips its `list_fn_*` cells forward, and the capability
gate fails until the declarations are updated in the same commit. That is the
mechanism — this file cannot silently go stale while the cells stay green.

## 7 · L0 landed — the representation is no longer the blocker

A list value **is** the `(| position: usize, len: usize |)` its `Types.ck`
declaration spells, by the same law that gives `String` the identical pair.
`ValueRepr::ListPtr` is deleted, not re-pointed: there is no list arm and no
string arm left in the frame-layout law, because the law now reads a `newtype`'s
declared representation off the interner's `newtype_rep` roster — the same table
the checker already types `.value` from. Measured, not read: `descriptor_list_len`,
`descriptor_list_len_empty`, `descriptor_list_len_across_fn`, and (the
generality check) `descriptor_newtype_float_pair`, whose `Geo` is two `f64`s and
would break any hard-coded two-pointer pair.

What this does **not** do: nothing in §1–§4 moved. Every `list_fn_*` cell landed
exactly where it was declared. The headline of this file still stands as
written — a list can be taken apart but not put together — but its stated cause
is now half-spent. Re-reading §"the headline": the spread `[v, ..rest]` needed a
count to copy, and the count now exists; what it still needs is the
expression-position spelling itself (E0048) or `Concat` over lists. So item 2
above is narrower than it was, and item 1 is untouched and still first.
