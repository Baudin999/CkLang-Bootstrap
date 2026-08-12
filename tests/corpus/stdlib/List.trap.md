# Traps — `List` (stdlib)

Declared gap between `List.ckh`/`List.ck` — the bounded-sequence library in
full intended CkLang — and today's unfinished compiler. Every claim below was
measured with a standalone probe against `ckc` at `35e871cb`; nothing here is
read off a doc. The per-function record is machine-checked in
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

## 3 · The function type — documented one way, parsed another

docs/types.md:113 writes `f: Fn(A) -> B`. That spelling does **not** parse
(E0031 + E0032 + E0019, then a top-level E0013 cascade that swallows the rest of
the file). The generic form `Fn<A, B>` parses and type-checks — arguments
first, return last, so `Fn<Acc, T, Acc>` is `(Acc, T) -> Acc`.

`List.ck` uses the generic form. Pinned by `list_fn_type_spelling`, which also
records where it stops: **codegen**, because the LAMBDA has no emission (LC8,
docs/lowering.md:262). A bare `let f = (n: Int) => n + k;` fails identically
with no function type in sight, so the type spelling is ahead of the lowering,
not behind it.

Either docs/types.md:113 or the parser is wrong. Naming which is an owner call,
not this file's.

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
4. **LC8 closure conversion** for the six higher-order functions.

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
