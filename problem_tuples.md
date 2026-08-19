# Problem class: the two tuple spellings are not the same type

**Cells: 5**

`plan_values_02.md` §2a gives a value two type-position spellings: the NAMED
tuple `(| a: Int, b: Int |)` and the POSITIONAL `Tuple<Int, Int>`. The named
spelling lowers. The positional spelling reaches the Cranelift verifier and is
rejected. And in one position, the named spelling loses its labels — which the
law says must survive to lowering.

## The mechanism

Two faults that look like one:

1. **The positional spelling has no layout.** `Tuple<Int, Int>` is accepted in
   every type position the grammar allows and given no frame plan, so whatever
   IR is emitted for it fails verification (`codegen: Backend`) or has no
   element load (`lower: ListLayout`). The NAMED spelling of the same shape
   runs — which is what proves this is a spelling gap and not a tuple gap.
2. **Labels are dropped where the element type is synthesized.** A `for`
   binder over a list of named tuples types the element at the UNNAMED tuple,
   so `p.a` is E0718 *"no field `a`"*. `plan_values_02.md` §2a is explicit:
   "internally, the named tuple is its own type carrying its `(label, type)`
   pairs (owner, 2026-07-17) — labels are not cosmetic and must survive TO
   LOWERING, so `t.position` resolves by name".

The `let mut` cell is a third, narrower thing: `mut_lower.rs` accepts a record
frame, and a named tuple is not registered as one.

## The cells

| cell | observed | fault |
|---|---|---|
| `positional_tuple_fn_parameter` | `codegen: Backend` | 1 — parameter position |
| `positional_tuple_local_annotation` | `codegen: Backend` | 1 — local annotation position |
| `positional_tuple_list_element_index_read` | `lower: ListLayout` | 1 — list element position |
| `named_tuple_for_binder_drops_its_labels` | `typecheck: E0718` | 2 — labels lost in the binder |
| `named_tuple_let_mut_binding` | `lower: RecordLayout` | 3 — no `let mut` frame for a named tuple |

## Worked examples

> These are capability cells copied verbatim, not sample code. Each is
> minimized to vary ONE position against siblings that run, which is what makes
> the conclusion "this position is broken" rather than "tuples are broken".
> Read them as probes; do not read them as how one would write CkLang.
>
> One trap when editing them: **there is no label punning.**
> `parse_tuple_component_label` (`ck_parser/src/type_expr.rs:203`) fires only on
> `Ident` followed by `:`, so `(| a, b |)` is a POSITIONAL literal of two
> variable references — not `(| a: a, b: b |)`. Rewriting a named literal into
> that shorthand silently changes which spelling is under test.

### 1. The positional spelling in a parameter

```ck
mod Main

fn sum(t: Tuple<Int, Int>) -> Int = 42

fn main() -> Int {
  let t = (| a: 40, b: 2 |);
  sum(t)                            // codegen: Backend
}
```

A bounded POD crosses a call as its fixed sequence of scalar words
(`plan_values_02.md` §4). Nothing in the law makes the parameter slot special,
and the NAMED spelling of the same shape runs. The structural assignability
rule is what lets the named-tuple value flow into the positional parameter —
the types agree; the layout does not exist.

### 2. The positional spelling on a local

```ck
mod Main

fn pair() -> (| a: Int, b: Int |) {
  (| a: 40, b: 2 |)
}

fn sum(t: (| x: Int, y: Int |)) -> Int {
  t.x + t.y
}

fn main() -> Int {
  let t: Tuple<Int, Int> = pair();   // codegen: Backend
  sum(t)
}
```

Both ends are named tuples that work. The only thing in the program that is
positional is the annotation in the middle, and it is the thing that breaks.

### 3. The positional spelling as a list element

```ck
mod Main

fn sum(t: (| x: Int, y: Int |)) -> Int {
  t.x + t.y
}

fn main() -> Int {
  let xs: List<Tuple<Int, Int>, 2> = [(| 40, 2 |), (| 1, 1 |)];
  sum(xs[0])                        // lower: ListLayout
}
```

LC4's index-read has no element load for the positional spelling. Note that
this cell also blocks `list_fn_zip`, whose result type is
`List<Tuple<Int, Int>, n>` — see `problem_collection_construction.md`.

### 4. Labels dropped in a `for` binder

```ck
mod Main

fn main() -> Int {
  let mut total: Int = 0;
  for p in [(| a: 40, b: 2 |)] {
    total with mut total + p.a;     // typecheck: E0718 — no field `a`
  }
  total
}
```

The list literal's element is a named tuple with labels `a` and `b`. The binder
types it at the unnamed tuple, so the label is gone by the time `p.a` is
resolved. The law says the labels must survive to LOWERING; here they do not
survive the binder.

### 5. `let mut` over a named tuple

```ck
mod Main

fn main() -> Int {
  let mut t: (| a: Int, b: Int |) = (| a: 40, b: 2 |);
  t.a + t.b                         // lower: RecordLayout
}
```

The immutable `let` of the same value runs. `mut_lower.rs:140-205` routes a
`let mut` binder into the record-frame path when `value_repr_of_ty` says
`ValueRepr::Record`; a named tuple does not report that, so it falls through to
the scalar arm and is refused. There is one `let mut` record law — this shape
just is not registered under it.

## What one fix clears

**Give `Tuple<T1, …, Tn>` the same layout the named tuple already has.** The
two spellings name the same type by `plan_values_02.md` §2a; today one has a
frame plan and the other does not. Three cells fall out of one change, and it
unblocks `list_fn_zip` in another class.

The remaining two are separate, smaller changes:

- **Carry `(label, type)` pairs through element-type synthesis** so a `for`
  binder over named tuples keeps its labels. One cell, and it is a correctness
  matter: labels are load-bearing by owner ruling.
- **Register a named tuple as a record shape in `value_repr_of_ty`** so
  `mut_lower` routes it to the frame path. One cell, and it is likely a
  one-line match arm.

## Fix order inside the class

1. `positional_tuple_local_annotation` — the smallest probe of fault 1.
2. `positional_tuple_fn_parameter` and `positional_tuple_list_element_index_read`
   should fall out of the same layout work.
3. `named_tuple_let_mut_binding` — independent, cheap.
4. `named_tuple_for_binder_drops_its_labels` — independent, touches type
   synthesis rather than layout.
