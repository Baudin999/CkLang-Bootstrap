# Problem class: a list is planned for ONE shape, and only that one

**Cells: 6**

LC4 plans a list as a two-word `(position, len)` descriptor over a buffer of
one-word scalar elements, reserved by the declared bound, initialized from a
literal, read by `xs[i]`. Every cell in this class is a list that is *slightly
not that* — held in a record field, filled from a call, replaced whole, empty,
or carrying wide elements — plus the record-side twin of the same "write path
beyond depth one" gap.

## The mechanism

Four gaps around the one supported shape:

1. **The list is not a local.** A list in a RECORD FIELD is planned as a
   projection and hands the backend a Floor IR shape it has no emission for.
2. **The reservation is not knowable from the initializer.** `let mut xs =
   make()` — the callee's return type carries the bound, the binder's
   initializer does not put a literal in front of the reservation planner.
   The refusal here is *right*; what is BROKEN is that valid source has no
   other way to say it.
3. **The write target is not a supported lvalue.** `xs with mut [40, 2, 0, 0]`
   on a `let mut` list, and `q.Home.Street with mut …` at depth two, are both
   `LowerError::WithMutTarget` — the whole-value replace works on a scalar and
   on a record, and the field-path store works at depth one.
4. **The element is wider than one word.** A `for` over a list literal of
   RECORDS is `LowerError::ForIterable` — the iterable SHAPE is accepted and
   the element WIDTH is what stops it (`loop_lower.rs:344-352`).

## The cells

| cell | observed | gap |
|---|---|---|
| `list_as_record_field` | `codegen: Unsupported` | 1 |
| `let_mut_list_local_from_a_call_does_not_lower` | `lower: ListLayout` | 2 |
| `list_index_into_an_empty_literal` | `lower: ListLayout` | 2 (the zero-element case) |
| `list_local_whole_value_rebind_does_not_lower` | `lower: WithMutTarget` | 3 |
| `record_nested_field_path_store_does_not_lower` | `lower: WithMutTarget` | 3 |
| `for_over_record_list_literal` | `lower: ForIterable` | 4 |

## Worked examples

### 1. A list in a record field

```ck
mod Main

record G { xs: List<Int, 4> }

fn main() -> Int {
  let g = G { xs: [1, 2, 42, 4] };
  g.xs[2]                          // codegen: Unsupported
}
```

A record field stores its value INLINE at the field's offset (records_02's
nesting law); a list is LC4's buffer word. The pass plans the projection
correctly and then hands the backend a shape it has no emission for. The index
read chains off the projection, which is the position that has no plan.

### 2. A list filled from a call

```ck
mod Main

fn make() -> List<Int, 4> = {
  [1, 2, 3, 4]
}

fn main() -> Int {
  let mut xs: List<Int, 4> = make();   // lower: ListLayout
  xs[1]
}
```

Read this cell carefully: **the refusal is correct.** The reservation is
unknowable from this initializer — `mut_lower.rs` takes the bound from the
BINDER's type and the fill level from the literal, and there is no literal.
What is BROKEN is that valid source has no other way to say "a `List<T, N>`-
shaped buffer, filled by a callee". The fix is a language-level answer, not a
patch to the refusal.

### 3. The zero-element literal

```ck
mod Main

fn main() -> Int {
  let xs: List<Int, 4> = [];
  xs[0] + 42                       // lower: ListLayout
}
```

`List<Int, 4>` reserves four slots; the literal wrote none. The `ListLayout`
carrier has no plan for a zero-element literal under an index. The self-hosted
compiler folds the same read to the reservation's zero — so the two compilers
disagree here, and the bootstrap is the one that is wrong.

### 4. The write paths — both `WithMutTarget`

```ck
mod Main

fn main() -> Int {
  let mut xs: List<Int, 4> = [1, 2, 3, 4];
  xs with mut [40, 2, 0, 0];       // lower: WithMutTarget
  xs[0] + xs[1]
}
```

`with mut <expr>` is the whole-value replace form. It rebinds a `let mut`
scalar and a `let mut` record. On a `let mut` list it does not.

```ck
mod Main

record Address { Street: Int }
record Person { Age: Int, Home: Address }

fn main() -> Int {
  let mut q: Person = Person { Age: 1, Home: Address { Street: 40 } };
  q.Home.Street with mut q.Home.Street + 1;   // lower: WithMutTarget
  q.Home.Street + q.Age
}
```

The flat twin — `w.a with mut …` at depth one — lowers and runs. **The
self-hosted compiler lowers this exact shape** at the coherence table's composed
offsets (`Gen.ck` cell `the_record_local_counts_and_writes_byte_for_byte`), so
the nested-path store is unambiguously CkLang. The bootstrap's `with mut`
lowering just does not walk a second projection yet. This is the flip target
for the D1 lane (`ck_lower` `mut_lower` — field paths beyond depth one).

### 5. A wide element in a `for` iterable

```ck
mod Main

record Edge { w: Int }

fn main() -> Int {
  let mut sum: Int = 0;
  for e in [Edge { w: 20 }, Edge { w: 22 }] {   // lower: ForIterable
    sum with mut sum + e.w;
  }
  sum
}
```

MA1.2b lowers two `for` iterables: a literal-endpoint integer range, and a list
LITERAL of one-word scalar elements. Both are statically bounded, so the trip
count is priced at compile time. This iterable is statically bounded too — the
SHAPE is accepted — and the element is a record frame, wider than one word.
`loop_lower.rs:344-352` refuses on the width.

## What one fix clears

There is no single mechanism here; there are four, and they are independent.
Sized by leverage:

1. **`with mut` field paths beyond depth one** — clears
   `record_nested_field_path_store_does_not_lower`, and it is the D1 lane's
   named flip target with a working selfhost implementation to copy from.
   Highest confidence, lowest risk.
2. **Whole-value replace on a list local** — clears
   `list_local_whole_value_rebind_does_not_lower`. Adjacent to 1, likely the
   same file.
3. **Wide elements in `for`** — clears `for_over_record_list_literal`, and it
   is the same widening the list-of-records work in cell 1 needs. Do 3 and the
   record-field list together.
4. **A list through a projection** — clears `list_as_record_field`. Bigger:
   the descriptor has to be readable from an offset inside another frame.
5. **The zero-element literal** — clears `list_index_into_an_empty_literal`.
   Small and self-contained; the selfhost's answer (fold to the reservation's
   zero) is the specification.
6. **A bound-carrying initializer form** — `let_mut_list_local_from_a_call`
   needs a DESIGN decision before it needs code. Leave it BROKEN until the
   language answers it; the refusal is honest today.
