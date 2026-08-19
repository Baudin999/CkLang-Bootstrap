# Problem class: a union that CARRIES something has no value representation

**Cells: 11** · **Ratchet weight: the single largest class.**

The one mechanism: `Option<T>`, and every `data` variant with a payload, is a
value the front half of the compiler types correctly and the back half cannot
lay out. Every cell below is the same missing thing seen from a different
position — constructed, matched, stored in a `let mut`, returned across a `or`
boundary.

## The mechanism

`ck_lower/src/lower/payload_lower.rs` builds a *tagged record* for a variant
with a payload: a tag word, then the payload slots at computed offsets. Three
things reach `LowerError::PayloadLayout` there — an arity mismatch against the
slot list, a value with no `floor_repr`, and a payload word-count that does not
match its slot. `LowerError::UnionValue` (`payload_lower.rs:364`) is the same
wall from the *construction* side: a value typed at the WHOLE union rather than
at one member.

`let mut` is the third face. `ck_lower/src/lower/mut_lower.rs:140-205` accepts
exactly three binder shapes — a one-word `Int`, a record frame, a list
descriptor. A union with a payload is none of the three, so
`let mut found: Option<usize> = Option::None` is `LowerError::MutLocalShape`
before anything about the fold is even reached.

## The cells

| cell | observed | position |
|---|---|---|
| `list_fn_at` | `lower: PayloadLayout` | `Option::Some::<Int>(c[i])` constructed |
| `list_fn_head` | `lower: PayloadLayout` | `at` again, through one call |
| `list_fn_last` | `lower: PayloadLayout` | `at` again, off the length |
| `list_fn_contains` | `lower: PayloadLayout` | `match` over `Option::Some(i)` |
| `list_fn_max` | `codegen: Unsupported` | `Option<T>` as the ACCUMULATOR |
| `list_fn_min` | `codegen: Unsupported` | `max`'s dual |
| `list_fn_find` | `lower: MutLocalShape` | `let mut hit: Option<Int>` |
| `list_fn_index_of` | `lower: MutLocalShape` | `let mut found: Option<usize>` |
| `grammar_form_set_payload_union_does_not_lower` | `lower: PayloadLayout` | an 8-variant recursive `data` CONSTRUCTED |
| `union_arm_of_a_whole_data_union_refuses` | `lower: UnionValue` | an `if` arm typed at the whole union |
| `union_return_of_a_bare_member_tail_refuses` | `codegen: Unsupported` | a `-> T or E` body that is unconditionally one member |

## Worked examples

### 1. Construction — the smallest form

```ck
mod Main

data TokenClass { Ident, IntLit, FloatLit, StrLit, ClaimedLit, Glyph }

data GForm {
   Tok(String<12>),
   Class(TokenClass),
   Seq(List<GForm, 16>),
   Alt(List<GForm, 32>),
   Rep(GForm, u16, u16),
   Opt(GForm),
   Ref(String<32>),
   Cap(String<32>, GForm),
}

fn main() -> Int {
  let t: String<12> = "record";
  let f: GForm = GForm::Tok(t);      // <-- lower: PayloadLayout
  match f {
    GForm::Tok(s) -> 42,
    _ -> 7
  }
}
```

`GForm::Tok(t)` is an ordinary value of an ordinary union. It resolves, it
type-checks, and then the tagged-record builder has no slot plan for it.

### 2. The stdlib's total index — the same wall through the library

`tests/corpus/stdlib/List.ck:103` is written exactly as the language intends:

```ck
fn at(i: usize, c: List) -> Option<Int> =
  match i < c.value.len {
    true -> Option::Some::<Int>(c[i]),
    false -> Option::None
  }
```

so the app that calls it dies at the construction inside the library:

```ck
mod Main

fn main() -> Int {
  let xs: List<Int, 8> = [1, 2, 3];
  let a = Collection::at(1::usize, xs);   // <-- lower: PayloadLayout
  42
}
```

`head` and `last` are `at` with a different index, so they fail identically.
This is why four stdlib functions are one bug, not four.

### 3. The `let mut` face — `MutLocalShape`

`List.ck:211`'s `index_of` never constructs anything the layout would reject.
It dies one step earlier, on the binder:

```ck
fn index_of(v: Int, c: List<Int, n>) -> Option<usize> {
  let mut i: usize = 0::usize;
  let mut found: Option<usize> = Option::None;   // <-- lower: MutLocalShape
  while<64> i < c.len {
    found with mut match found {
      Option::Some(at) -> found,
      Option::None ->
        match c[i] == v {
          true -> Option::Some::<usize>(i),
          false -> Option::None
        }
    };
    i with mut i + 1::usize;
  }
  found
}
```

`mut_lower.rs` accepts an `Int` word, a record frame, or a list descriptor.
A payload-carrying union is a fourth shape and there is no arm for it.

### 4. The `or` boundary — `UnionValue`

```ck
mod Main

data Refusal { NotOpened, NotAFile }
record Tally { files: Int }

fn why() -> Refusal = Refusal::NotAFile

fn fold(n: Int) -> Tally or Refusal {
  if n > 100 {
    why()                      // <-- the arm's type is the WHOLE union
  } else {
    Tally { files: n }
  }
}

fn main() -> Int {
  match fold(3) {
    t: Tally   -> t.files
    w: Refusal -> 7
  }
}
```

UN1's construction tier can tag an arm whose value is ONE member. `why()` is
typed at `Refusal` — the whole union — so there is no member to tag with, and
the pass refuses honestly rather than mis-tagging. The sibling cell
`union_return_of_a_bare_member_tail_refuses` is the same gap from the other
end: the pass is never told the DECLARED return type, so

```ck
fn f() -> Int or Refusal = 5
```

cannot see that `5` needs the `Int` tag of an `Int or Refusal`.

## What one fix clears

Give a payload-carrying union a real value representation: a tag word plus a
payload region sized to the WIDEST variant, registered in `value_repr_of_ty` so
`mut_lower` accepts it as a fourth binder shape.

**Where the representation already exists, and where it does not.** The tagged
frame is written. `ck_lower/src/layout/union.rs` computes it today, with
`PAYLOAD_OFFSET`, `union_frame` (tag word plus the widest member's words), and
`ValueRepr::Record` for the mixed case. What is missing is the *reach*.
`ty_repr` sends only `Ty::Union(members)` to `union_repr`
(`layout/mod.rs:438`), and `Ty::Union` is the STRUCTURAL `T or E` union across
families. A declared `data` union is `Ty::Nominal`, so it falls to the arm above
it, `exprs.record_layout(*id).map(ValueRepr::Record)`, a `data` declaration has
no record layout row, and the answer is `None`. That is why
`let mut found: Option<usize>` is `MutLocalShape`: not because the frame law is
unwritten, but because a nominal `data` union never asks it. Read those two arms
before costing this class.

That single change turns 8 stdlib `List` calls green (`at`, `head`, `last`,
`contains`, `max`, `min`, `find`, `index_of`), unblocks the whole `data GForm`
grammar engine, and closes both `or`-boundary gaps. It is the highest-leverage
fix on the board.

**It does not gate `problem_collection_construction.md`.** Corrected
2026-08-19; this section used to claim it did. None of that class's six cells
touches a payload-carrying union. `filter` returns `List<Int, n>`
(`List.ck:244`), and `find`, the cell that reads as its sibling, is one of the
eleven above rather than one of theirs. Those six wait on the producer form, a
closure, and a tuple element. Not on this.

## Fix order inside the class

1. `grammar_form_set_payload_union_does_not_lower` — the pure construction
   probe, no library, no `Option`. Fix here first; it is the mechanism naked.
2. `list_fn_at` — the same construction reached through the stdlib. `head` and
   `last` and `contains` fall out of it for free.
3. `mut_lower.rs`'s fourth arm — clears `find` and `index_of`, and `max`/`min`
   which carry the union as the accumulator.
4. The two `or`-boundary cells — these need the pass to be handed the declared
   return type, which is a separate (smaller) change on top.
