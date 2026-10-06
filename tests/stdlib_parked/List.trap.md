# Traps — `List` (stdlib)

Declared gap between `List.ckh`/`List.ck` — the bounded-sequence library in
full intended CkLang — and today's unfinished compiler. Every claim below was
measured with a standalone probe against `ckc`; nothing here is read off a doc.
The per-function record is machine-checked in `tests/capability/list_fn_*.cktest`
(24 cells) and is the authority — this file is the narrative, the cells are the
gate. **Where the two disagree, the cells are right**: three of this file's
sections have now been withdrawn after the compiler moved past what they
claimed, and the cells caught each one.

## The headline — WITHDRAWN. A list can be put together, and most of it never needed to be

This file's headline used to read *"a list can be taken APART but not PUT
TOGETHER"*, and called it "the single finding of this slice". It is withdrawn on
two counts, and the second one is the interesting one.

**Count one: the constructor exists, and it is pure CkLang.** `++` on lists now
runs. `Prelude.ck` carries
`impl Concat<List<Int, sa>, List<Int, sb>, List<Int, sa + sb>>` — the String
impl directly above it with an element stride in place of a byte stride,
written over `Alloc::os_acquire`, two `Bytes::copy` loops and the generic
newtype construction. No new surface, no new intrinsic, no codegen arm. What had
been missing was never a spelling; it was a **count**. A copy needs to know how
much to copy, and until L0 (`f544bc08`) gave a list value the
`(| position, len |)` descriptor `String` carries, there was no length to copy
by. Measured: `list_fn_concat`, `list_concat_elements` (21 — contents and
stride, because the length alone is a false green), `list_concat_empty_operand`,
`list_concat_mixed_bounds`.

And the cons constructor the eight producers wanted is two things the language
already had, with no spread production added:

```
let one: List<Int, 1> = [v];   // v is a runtime value
one ++ rest                     // → runs (list_cons_constructor)
```

**Count two, and this is the part the old headline got backwards: most of the
"producers" never needed a constructor at all.** A list is a **span over
memory** — `(| position: usize, len: usize |)`, an address and a count — **not a
container** (owner, 2026-08-12). Two lists may be spans over the identical
buffer and nothing objects, because a list is immutable: a view can never
observe a write the original did not make.

So `tail`, `take` and `drop` place no elements anywhere. They are descriptor
arithmetic — one add, one subtract, **zero bytes copied** — and all three now
run (`list_fn_tail`, `list_fn_take`, `list_fn_drop`), with the zero-copy claim
pinned by address rather than asserted: `list_view_shares_the_buffer` checks
that the tail's `position` is the original's plus one stride, which a
copying implementation would fail while passing every length check.

The old table's middle row is still true and no longer matters:

| spelling | position | result |
|---|---|---|
| `[v, ..rest]` | **pattern** (match arm) | parses and binds; still `lower: UnsupportedMatch` |
| `[v, ..rest]` | **expression** | **E0048** — no spread production, and none is needed (see above) |
| `[v] ++ rest` | expression | resolves; `codegen: Unsupported` for the LITERAL operand only (`list_concat_literal_operand`) — the let-bound spelling runs |

**The corrected split**, which is not the old consumer/producer one:

* **Views — no reservation, running:** `tail`, `take`, `drop`.
* **Reads — no reservation, running:** `len`, `is_empty`.
* **Genuinely place new elements — need a reservation:** `concat` (landed),
  and `reverse`, `map`, `filter`, `zip` (not landed — see §6).

**What the old headline cost.** It was not merely stale; it pointed the reader
at the wrong work. Treating every producer as needing storage is what produced
`List.ck`'s O(n²) frame claim (now withdrawn there too) and what made
`reverse_onto` recurse to pay for a tail that costs nothing. The error came from
modelling a list as a container. One sentence from the owner — *a list is a
span* — deleted more work than any amount of compiler machinery would have
added, which is the whole argument for reading the design before growing it.

**No `Region`, no `Alloc`, no `Floor` in `List.ck`.** That constraint still
holds inside this module: `grep -c 'Floor\|Alloc\|Region' List.ck` is 0. The one
place a reservation genuinely happens is the `Concat` impl, and it lives in
`Prelude.ck` next to the String impl it mirrors.

## 1 · The bound-generic call — E0706 on FREE functions, gone through TRAITS

This section used to open *"Every call — E0706"* and claim **"the bound-generic
call is the load-bearing gap for this library; everything else is behind it."*
That is withdrawn. **Not one `list_fn_*` cell reads E0706 today.**

The shape that drew it is now refused where it is declared:

```
fn count<n: Size>(xs: List<Int, n>) -> usize = xs.value.len
//       ^ error[E0768]: `n` is a value binder on a fn, and a fn binds types only
```

A fn binds no size (R13, `redesign_lists.md`; cell `const_generic_fn_call`).
The same function is `fn count(xs: List<Int>) -> usize`, a bound-free
parameter that accepts every bound (`docs/05-control.md`, ruling 2).

**The trait shape dissolves it**, which is exactly what `List.ck`'s header always
said the trait rewrite was for: an impl head BINDS the bound, so
`Collection::len(xs)` has nothing left to infer. Measured, running:
`list_fn_len`, `list_fn_is_empty`, `list_fn_tail`, `list_fn_take`,
`list_fn_drop`, `list_fn_drop_past_the_length`, `list_fn_concat`.

The impl head's size binder repeated in a **method signature**,
`fn count(c: List<Int, n>)`, runs: the method is stamped per bound
(`impl_method_signature_size_param`). The bare spelling, `fn len(c: List)`, is
one copy for every bound, which is why the library keeps it wherever a body
reads no bound: `Concat<String<sa>, String<sb>, String<sa + sb>>` in
`Prelude.ck` has been written `fn concat(a: String, b: String)` since the
operators slice.
The rule is documented in `ck_types::impl_conformance::conforms` — nominal type
arguments are compared pairwise **only when both sides carry them**, so a bare
head conforms.

The walls that actually remain are the ones §1 used to say nothing ever reached:
the Option payload layout (`lower: PayloadLayout` — `at`, `head`, `last`), the
cons match pattern (`reverse`, `map`, `filter`, `zip`, behind the pattern tail
of item 4 in §6), and the `Option<T>` accumulator (`lower: PayloadLayout` —
`index_of`; `find` and `reduce` stop before it at `lower: Lambda`, item 5). None of the three is list-shaped.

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

Seven of the twenty-four `list_fn_*` cells run. What the rest are waiting on,
and **none of it is list-shaped any more**:

- ~~**1. bound-generic calls resolve `n`**~~ — **DONE**, by the trait rewrite,
  not by a compiler change (§1). This was called "the load-bearing gap"; it was
  a consequence of the free-function draft.
- ~~**2. a list constructor exists**~~ — **DONE**. `++` on lists runs, in pure
  CkLang (`list_fn_concat`). And most of what wanted it turned out to want
  nothing: `tail`/`take`/`drop` are spans, not constructions (the headline).
- **3. the Option payload lowers** (`lower: PayloadLayout`) — `at`, `head`,
  `last`. They return `Option<Int>`; the list half of each already works.
- **4. the cons pattern lowers** (`lower: UnsupportedMatch`,
  `list_cons_match_arm`) — `reverse`, `map`, `filter`, `zip`. Those four stop
  one wall earlier today, `monomorphize: BoundFreeArgument`: each method is
  stamped per `n` and hands its list to a bound-free helper, and inside the
  helper's stamp the pattern tail keeps the template's bound-free type, so the
  recursive call has no bound to stamp by. Note this is the
  DESTRUCTURING side; constructing is done. The `rest` binder is a view at run
  time, `position + stride` and `len - 1`, and its type is `List<T, n-1>`
  (R14, `redesign_lists.md`), so a recursion takes a bound-free parameter;
  handing the tail back to a `List<T, n>` parameter is E0702 and correct
  (`list_rest_binder_narrows_the_bound`).
- **5. a `let mut` `Option<T>` accumulator lowers** (`lower: PayloadLayout`,
  measured 2026-09-29) — `index_of`, and `find` once its lambda lowers. Every
  `let mut` value binds a frame of its own since `redesign_lists.md` V1; a
  generic union has no frame to bind until layouts are keyed by instantiation
  (V2). `reduce` and the five folds written as one call to it
  (`sum`, `max`, `min`, `all`, `any`) stop earlier today,
  `monomorphize: UnsubstitutedVar`: `reduce<Acc>`'s accumulator is the method's
  own binder, and no argument pins it yet (R11).
- **6. static specialisation of a `Fn(..)`-typed parameter** — `map`, `filter`,
  `all`, `any`, `reduce`, `find`. The callee is known at the call site, so it
  becomes a direct call.
- **7. an empty reservation** — not a wall, a cost. The slot write exists,
  `out[i] with mut v` (`list_element_store_at_the_length_appends`), and since
  `redesign_lists.md` V1 `let mut out: List<Int, 4> = []` lowers and reserves
  its bound (`a_mut_list_bound_to_an_empty_literal_takes_its_first_append`).
  The four element-placing producers still recurse where one reservation and n
  stores is the right shape; rewriting them is V2's.

Item 6 previously read "**LC8 closure conversion**". **That was wrong**, and it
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

When this section was written it ended: *"nothing in §1–§4 moved. Every
`list_fn_*` cell landed exactly where it was declared. The headline of this file
still stands as written."* That reading was too cautious by exactly one step.

The `len` word L0 landed **was** the whole blocker, and the slice that followed
spent it twice over. Once as a **count**, which is what a copy needs and what
made the `Concat` impl writable — the section correctly guessed this ("the
spread needed a count to copy, and the count now exists") but still expected new
surface to be required, and none was. And once as a **span**, which nobody had
read it as: `(position, len)` is an address and a count, so `tail`/`take`/`drop`
are arithmetic on those two words and copy nothing. Seven cells moved forward on
one descriptor, and the compiler did not change to make any of them move.

The lesson is the one this file keeps re-learning. The representation was never
the blocker after L0; the **model** was. Reading a list as a container is what
produced "a list can be taken apart but not put together", the O(n²) frame claim
in `List.ck`, and the recursion in `reverse_onto` that pays for a free tail.
One sentence — *a list is a span over memory, not a container* — retired all
three.
