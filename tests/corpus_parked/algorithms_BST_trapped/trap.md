# Traps — algorithms_BST_trapped

Declared gap between this app (full intended CkLang) and today's unfinished
compiler. Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`); ratchet down as the compiler grows.

**No front-end traps.** `ckc check --traps` reports the app clean. This is also
the app with the FEWEST typecheck errors of the five — four — which is the
point: a self-recursive `data` sum is almost entirely supported today. The gap
it exposes is not a compiler bug at all; it is § 2.

## 1 · Typecheck — `ckc sizes` (4 errors, re-measured 2026-08-18)

```
E0702  Main.ck:99:39   argument has type `List<i64, 15>`, parameter declared
                       with type `List<i64, 16>`
                       [k, ..rest] -> grow(insert(t, k), rest)
E0723  Main.ck:114:46  unhandled variant `List<i64, 34>` in
                       `List<i64, 16> or List<i64, 34>`
E0728  Main.ck:173:20  no method `equals` on type `List<i64, 16>`   (x2)
```

Still four errors, but not the same four. **`concat` closed**: the previous
revision declared `E0728 no method concat` on
`(inorder(l) ++ [x]) ++ inorder(r)`, and `++` now resolves — which is what
produces the new E0723, because the concatenation's widened bound
(`List<i64, 34>`) meets a `List<i64, 16>` return as an `or`-union of two bounds
rather than as one type. `equals` is the last list row with no impl.

All three rows are priced elsewhere: `Equals` in
`algorithms_MergeSort_trapped/trap.md` § 1, the shrinking/growing bound in
`algorithms_BFS_trapped/trap.md` § 1. Nothing here is specific to trees.

**What did NOT error is the finding.** All of the following are clean:

* the self-recursive declaration `data Tree { Leaf, Node(Tree, Int, Tree) }`;
* `match` on it with positional-payload patterns binding three subtrees
  (`Tree::Node(l, x, r)`);
* two `when` guards on the same pattern selecting different arms, with the
  unguarded repeat of that pattern as the exhaustive third case;
* constructing nested variants (`Tree::Node(Tree::Leaf, v, Tree::Leaf)`);
* `rec<9>` on five separate self-recursive functions.

`insert` is four arms and reads as the textbook definition of a BST. The
language handles algebraic data types well and the corpus was not previously
demonstrating it.

## 2 · A recursive `data` has no declared bound — the question for the owner

**The type in this app is copied from the documentation.** docs/types.md:111,
under "Generics":

```
data Tree<T>   { Leaf, Node(Tree<T>, T, Tree<T>) }
```

**And the memory model cannot size it.** The arena calculator's own vocabulary
names the gap exactly (`ck_types/src/arena_size/mod.rs:116-119`):

```rust
/// A recursive type with no declared depth bound (a record that reaches
/// itself through its fields). Sizing would not terminate; FS5.1 owns
/// declared recursion-depth bounds.
Recursive,
```

and the walk that produces it (`mod.rs:558-561`, and the record twin at
`mod.rs:580-583`) cuts the expansion the moment a type reaches itself:

```rust
if self.stack.contains(&id) {
    let label = self.layout.type_name(id);
    return unsizable(path, &label, UnboundedReason::Recursive);
}
```

docs/stdlib.md:445 confirms it at the slice level: *"`Ty::Unknown`/`Var`/`Fn`/
`Error`/named-payload-variant/**recursive-type** all reported unbounded, never
guessed."*

So a `Tree` value is honest-but-unbounded, and an actor holding one has no
computable arena size. That collides head-on with the reason the bound is
mandatory in the first place (docs/types.md · "Collections carry a maximum
size"):

> A record's max size is the sum of its fields' max sizes. … The compiler
> computes the arena size per actor by walking these bounds. **Out-of-memory
> becomes a designed-in failure mode, not an emergent one**: either the bounds
> compose to fit and the actor cannot OOM by construction, or the compiler
> rejects the actor declaration.

For a `Tree` it does neither: it accepts the declaration and reports the size as
unknown.

**Note what `rec<N>` does and does not do.** This app writes `fn rec<9> insert`,
and that bounds the *call chain* — how deep the recursion may go — not the
*value*. The two are related but not the same: `rec<9>` says nothing about how
many `Node`s a tree holds, and a `rec<9>` walk over a tree built by a different
function is bounded on a value whose depth nothing declared. The comment in the
compiler is explicit that the two are separate work items: "FS5.1 owns declared
recursion-depth bounds", filed against the *type*, not the loop.

**The pattern the rest of the language follows.** Every other place where a value
could grow without limit closes the hole with a number written in the syntax:

| unbounded thing | how the bound is declared | enforced |
|---|---|---|
| a sequence | `List<Int, 12>` | type identity |
| text | `String<64>` | type identity |
| a keyed table | `Map<K, V, 100>` | type identity |
| an iteration | `while<128>` | at runtime, `IterationBound::Exceeded` |
| a call chain | `rec<13>` | declared; not enforced at runtime today |
| **a recursive value** | **— nothing —** | **—** |

**This app does not propose a spelling.** Inventing one would be exactly the
move `/CLAUDE.md` forbids ("I propose a new keyword or surface form to close a
gap" is listed as a tell). What it does is state the tension precisely and hand
it over:

> `data Tree { Leaf, Node(Tree, Int, Tree) }` is the documentation's own example
> of a `data` declaration, and it is a value whose size the memory model reports
> as unbounded. Either recursive `data` needs a declared depth the way `List`
> needs `N` — in which case the docs' example is under-specified and the
> language grows one number — or recursive values are deliberately outside the
> bounded-everything envelope, in which case docs/types.md should say so where
> it declares the bound mandatory. Which?

It is worth adding that a third answer exists and may be the real one: a bounded
recursive structure can already be written *without* recursion in the type — a
`List<Node, N>` of records with integer child indices is exactly a bounded tree,
and it is what `algorithms_DFS_trapped` and `algorithms_TopoSort_trapped` do
with their graphs. If that is the intended CkLang answer, then docs/types.md's
`Tree<T>` example is the thing that should change, not the language.

## 3 · Acceptance — what "done" looks like

When the gaps above close, this app runs and **exits 42**. Each property has its
own exit code (1..5):

| # | property | value |
|---|----------|-------|
| 1 | `inorder(tree())` | `[1, 3, 4, 5, 7, 8, 9]` |
| 2 | `member(tree(), 4)` | `true` |
| 3 | `member(tree(), 6)` | `false` |
| 4 | `height(tree())` | `3` |
| 5 | `inorder(insert(tree(), 3))` | equal to `inorder(tree())` |

Property 1 is doing double duty on purpose: in-order traversal of a search tree
is the ascending key order, so a list that comes back sorted is simultaneously
"the traversal is right" and "the tree obeys the search invariant". A broken
`insert` that put larger keys left would produce a list that is not sorted, and
property 1 catches it without a separate invariant check ever being written.

## R · Re-verification against standalone probes

Every claim in this file has been re-checked with a **minimal standalone
program** — the smallest source that exercises just that construct — rather than
inferred from this app's own diagnostics. That discipline exists because one
earlier claim in this family (`algorithms_BFS_trapped`, "an error variant cannot
carry its hint") turned out to be an authoring bug in the app, not a gap in the
language: the app declared a payload-free variant and called it with an
argument. It survived a documentation re-read and died to a six-line probe.

Confirmed standalone for this app:

| claim | minimal probe | result |
|---|---|---|
| the shrinking tail | `fn rec<9> count(xs: List<Int,8>) -> Int = match xs { [] -> 0, [_, ..rest] -> 1 + count(rest) }` | `E0702 List<i64,7>` vs `List<i64,8>` |
| `++` on lists resolves, and widens the bound | `fn f(a: List<Int,8>, b: List<Int,8>) -> List<Int,16> = a ++ b` | CLEAN (2026-08-18); the narrower `-> List<Int,8>` spelling is `E0722` (returning `List<i64,16>` is outside the declared surface) |
| `==` on lists has no impl | `fn f(a: List<Int,8>, b: List<Int,8>) -> Bool = a == b` | `E0728 equals` |
| the recursive `data` itself is fine | `data Tree { Leaf, Node(Tree, Int, Tree) }` + `insert` / `member` / `inorder` / `height` | CLEAN — five `rec<9>` fns, guard-selected arms, nested construction |

The § 2 sizing claim is **not** a `ckc check` diagnostic and is not probeable
that way — it is a property of the arena calculator, cited to its source
(`ck_types/src/arena_size/mod.rs:116-119` and `:558-561`) and to
docs/stdlib.md:445. It is stated as a question for the owner, not as a measured
compiler refusal.

Ratchet: delete a section above as its slice lands, and when the file is empty,
delete `trap.md`, write `ck_driver/tests/algorithms_bst_trapped_run.rs`, and add
the app to `RUNTIME_TESTED`.
