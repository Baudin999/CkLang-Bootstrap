# Traps — algorithms_DFS_trapped

Declared gap between this app (full intended CkLang) and today's unfinished
compiler. Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`); ratchet down as the compiler grows.

This is the **aspirational twin** of `algorithms_DFS`. Same graph, same
algorithm, same answers — written the way the language means it, rather than the
way today's lowering can already run it. The running sibling is what survived
the trip through Floor IR: a bitmask instead of a `Set`, a `match` arm per node
instead of a `List<Edge, 12>`, a base-16 digest instead of list equality, a
`while<12>` over an index instead of `[e, ..rest]`. Every one of those
substitutions is a compiler gap, priced below.

**No front-end traps.** Every name resolves, every module links, every record
and `data` declaration is well-formed — the corpus harness is resolution-only,
so it sees this app as clean. The wall is downstream, in typecheck and then in
lowering, which is why this file carries prose and no `### Main.ck` block: there
are no diagnostics for the harness to reconcile. What follows is the work list,
in pipeline order.

## 1 · Typecheck — `ckc check` (8 errors)

### Higher-order list operations (LC9) — 4 errors

```
E0728  Main.ck:65:11   no method `filter` on type `List<Edge, 12>`
E0728  Main.ck:90:20   no method `contains` on type `List<i64, 12>`
E0728  Main.ck:92:31   no method `contains` on type `List<i64, 12>`
E0728  Main.ck:189:40  no method `contains` on type `List<i64, 12>`
```

`out_edges` is `g.edges.filter((e: Edge) => e.src == v)` and `colour` is two
`.contains(v)` probes — the whole reason the search never touches an index. Both
are the LC9 row in [docs/lowering.md](../../../docs/lowering.md): *"`List::map` /
`filter` / `len` become **CkLang stdlib** fns using `for` + `CallIndirect` on the
passed closure"*, behind LC8's closure lowering. Nothing here needs new
intrinsics or new surface — it needs `List.ck` written in CkLang over the `for`
the compiler already lowers, plus `Equals` for `contains`.

Note what the error says: *"no trait implemented for it declares `filter`"*. The
method-call machinery is there; the trait is not.

### The const-parameter pin on a `fn` call — 4 errors

```
E0706  Main.ck:114:10  cannot determine type argument `n` for `explore`
E0708  Main.ck:114:10  turbofish provides 0 type arguments, `explore` declares 1
E0706  Main.ck:123:19  cannot determine type argument `n` for `explore`
E0708  Main.ck:123:19  turbofish provides 0 type arguments, `explore` declares 1
```

`explore` folds across a shrinking list, so it is generic in the bound:

```
fn explore<n: Size>(g: Graph, w: Walk, pending: List<Edge, n>) -> Walk =
  match pending {
    [e, ..rest] -> explore::<n - 1>(g, cross(g, w, e), rest)
    _ -> w
  }
```

The bound is part of the type's identity and narrowing is explicit
([docs/types.md](../../../docs/types.md) · "Collections carry a maximum size":
*"`List<Int, 12>` and `List<Int, 13>` are **distinct types** … widening or
narrowing is explicit"*), so the tail of a `List<Edge, n>` is a
`List<Edge, n - 1>` and a fixed `List<Edge, 12>` parameter is simply the wrong
signature — writing it that way instead earns one honest
`E0702: argument has type List<Edge, 11>, parameter declared with type List<Edge, 12>`.

Two things are missing at the call site. Inference is synthesis-only, so `n` is
not recovered from the argument (E0706) — which is exactly what the turbofish
exists to answer. But a **value** argument in a call-site turbofish counts as
zero type arguments (E0708): the const-parameter mechanism landed for
`impl`-head return types (owner ruling B, 2026-07-19), and
[docs/types.md](../../../docs/types.md) says the use-site resolution step is
*"deliberately not built"*. A `fn` generic over `size: Size` cannot be called
today. Either the pin learns to carry a value argument (and to fold `n - 1`), or
the bound is inferred from the argument's own type — one of the two, and the
choice is a design decision, not a bug fix.

## 2 · Lowering and codegen — the wall behind typecheck

These do not appear in `ckc check` output because typecheck stops first. Each
was measured on a reduced probe; the messages are verbatim.

**A list of records has no layout.** `List<Node, 12>` and `List<Edge, 12>` are
the entire premise of "the graph is data":

```
ckc: lowering failed: cannot plan the list layout: an element's representation
is outside the frame law, or the index-read has no scalar element to load (LC4)
```

Only one-word scalar elements lower today. `g.nodes[a.preorder[4]].name` — index
a list of records, project a field — is the shape to aim at.

**A record cannot hold a list.** `Graph` holds two, `Walk` holds three:

```
ckc: codegen failed: unsupported Floor IR form
```

**`for` cannot walk a list of records.** The sibling's fallback, for the record:

```
ckc: lowering failed: the `for` does not lower yet: the iterable must be a
literal-endpoint integer range (`0..5`) or a list LITERAL of one-word scalar
elements, and the binder a bare name / `_` — a list value carries no runtime
length (LC4's one buffer-pointer word), so dynamic-length list iteration awaits
the list-length materialization slice
```

**`++` and `==` on lists are unproven.** `w.preorder ++ [v]` (Concat) and
`a.preorder == [0, 1, 3, 6, 8, 4, 2, 5, 7]` (Equals) draw no diagnostic at all
today — `List` composes both traits in `Types.ck`, but no impl exists and
nothing has run one. Building a list up value by value is what the sibling
cannot do at all; comparing two lists is what forces it into a base-16 digest.

**A whole-record rebind from a non-brace value has no arm.** Not used by this
app, but it is the one rough edge left in the sibling's neighbour fold. A
`let mut` record local works — it binds a frame and mutates in place, by the one
record + `let mut` law (`ck_lower::lower::mut_lower`, `mut_records`), which is
the same law an actor's `state` block rides. Both mutation surfaces lower:
`w.field with mut e` stores over that field's slot, and `w with mut { f: …, … }`
stores each override. What is missing is the third: `w with mut next`, where
`next` is a record-VALUED expression (a call or `match` result) rather than a
brace literal:

```
ckc: lowering failed: the `with mut` target does not lower yet: mutation covers
an actor `state` field (a word store into the actor's state region) and a
`let mut` local (an SSA register rebind, no store) — `Buffer` builders and field
paths land with their own slices
```

The arm is a copy: lower the value to its frame (`lower_record_like` already
returns base + layout), then load/store each slot into the target's frame.
Rebinding the target local to the value's base instead would be one line — and
would alias two live records onto one frame, so the copy is the point.

## 3 · Parser — the list-pattern arm ordering

Not a declared trap (it is written around, in the source), but it is a real
finding and belongs here. This does not parse:

```
match pending {
  [] -> w
  [e, ..rest] -> explore(g, cross(g, w, e), rest)
}
```

The first arm's body `w` is followed by a `[`, so the postfix loop consumes the
next arm as an INDEX expression on it (`w [e, ..rest]`), and the match body
unravels into nine cascading parse errors (E0301, E0079, E0062, E0063, E0048…).
The same happens with the arms swapped — `…, rest)` followed by `[]` indexes the
call's result. Any arm body ending in an indexable primary, followed by a
list-pattern arm, is ambiguous.

**Correction (verified by probe).** An earlier revision of this file said the
app had to contort — spelling the empty case `_ -> w` after the cons arm — to
sidestep this. It does not. **A comma separator already fixes it**, and the app
now uses it:

```
match pending {
  [] -> w,
  [e, ..rest] -> explore::<n - 1>(g, cross(g, w, e), rest)
}
```

That parses clean, in the arm order `docs/syntax.md` · "List patterns" itself
writes. The comma is what my own last paragraph asked for — "an arm terminator"
— and the grammar already accepts it.

So the finding shrinks, and sharpens. The separator is **accepted but specified
nowhere**: `docs/syntax.md` has no `match` production, and the stdlib uses both
spellings (`Types.ck:310` comma-separated, `Prelude.ck:524` bare). Today a
program parses or unravels depending on whether its author happened to type a
comma — and when it unravels, the nine cascading errors name the *index
expression*, never the missing separator. The decision is whether the separator
becomes mandatory grammar (and E0079's message learns to suggest it), not
whether one exists.

The pattern parser itself was never the problem — it handles `[e, ..rest]`
(`RestPattern ::= .. Ident?`, `ck_parser/src/pattern.rs`); only the
expression/arm boundary is ambiguous. The sibling family found the same
token-read-in-the-wrong-role class elsewhere: `x::Wrap<Int>` on an identifier
receiver raises **E0146** ("same-precedence operators do not chain"), which can
only fire if `<` and `>` were parsed as comparisons
(`algorithms_MergeSort_trapped/trap.md`).

## 4 · Acceptance — what "done" looks like

When the gaps above close, this app runs and **exits 42**. Each property has its
own exit code (1..7), so a partial answer names itself:

| # | property | value |
|---|----------|-------|
| 1 | `a.preorder` | `[0, 1, 3, 6, 8, 4, 2, 5, 7]` |
| 2 | `a.postorder` | `[8, 6, 3, 4, 1, 7, 5, 2, 0]` |
| 3 | `a.back` | `[Edge { src: 8, dst: 0 }]` |
| 4 | `g.nodes[a.preorder[4]].name` | `"i"` |
| 5 | `b.preorder` | `[9, 10, 11]` |
| 6 | `b.back` | `[Edge { src: 11, dst: 9 }]` |
| 7 | `a.preorder.contains(9)` | `false` |

The sibling `algorithms_DFS` already proves those answers are the right ones (it
computes the same two walks over the same graph and exits 42 today), so a
disagreement here is this app's bug, not the algorithm's.

Ratchet: delete a section above as its slice lands, and when the file is empty,
delete `trap.md`, write `ck_driver/tests/algorithms_dfs_trapped_run.rs`, and add
the app to `RUNTIME_TESTED` — at which point the running sibling has served its
purpose and the two can be reconciled into one.
