# Traps — ml_othello

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

`ml_othello/` carries **no `### <File>` heading at all**, because every one of
its five module files is clean both ways — the `fibonacci` shape, a ratchet run
to completion before it started. That is not luck: every construct the app is
built from was probed standalone against today's `ckc` first, and the file layout
was designed around what came back. This file records the five findings that
came out of that work, so the corpus does not lose them.

## 1 · The app compiles clean; what it cannot do yet is *lower*

`ckc check tests/corpus/ml_othello` reports the whole app clean, and the corpus
gate reads front-end diagnostics only. It does not follow that the app runs.
Two capability cells say it does not:

* `tests/capability/list_as_record_field.cktest` — a `List` as a record field,
  indexed through the projection, is `codegen: Unsupported`. `Board` is exactly
  that: `record Board { cells: List<Disc, 64>, turn: Disc }`, read as
  `b.cells[i]` on nearly every line of `Othello.ck`.
* `tests/capability/record_as_list_element.cktest` — a record as a list element
  is `lower: ListLayout`. `directions()` is a `List<Step, 8>`.

And the app's central idiom is in the same state. The cell write
`take ++ [v] ++ drop`, bound through an annotated `let` slot, was probed on a
bare `List<Int, 4>` — no record, no user element type, nothing exotic — and
`ckc run` answers `codegen failed: unsupported Floor IR form`. `List` has no
`set`, so that expression is the *only* spelling of a list write there is; until
it lowers, no program that updates a bounded list reaches a binary. Every board
write and every weight update in this app is one of those.

So the honest statement of this app's status is: **the surface is complete and
the front end accepts all of it; the back half has no emission for bounded-list
update.** Declared here rather than left silent, because `check` is the surface
most authors stop at.

## 2 · `let x: T = e` narrows a computed concat bound; `e::T` does not

values.md · "Self-typing and coercion" rule 3 says `let x: T = e` and `e::T` are
*"the SAME one coercion operation on two surfaces"*. They are not.

The concatenation `(xs.take(i) ++ [v]) ++ xs.drop(i + 1)` has the computed bound
`i + bucket(1) + (n − i − 1)`, which is wider than `n`. Returned directly, or
pinned with the coercion turbofish `(…)::List<Int, n>`, it is
`E0722: returning List<i64, 10> is outside the declared surface List<i64, 4>`.
Initialising a slot declared `let joined: List<Int, n> = …` and returning
*that* is clean. Two surfaces, one of them documented as the other's twin, and
they disagree.

This is the sharpest finding in the app and it is not cosmetic: since `List` has
no `set`, which surface closes the bound decides how every bounded-collection
update in the language is written. `Othello::set_at`, `Othello::set_cell` and
every caller of them lean on the `let` form.

Probed side by side, the two functions differing only in the coercion surface,
and exactly one `E0722` fires — on the turbofish half.

## 3 · A `data` variant does not lift to its union across a module boundary

Inside the module that declares `data Disc { Empty, Black, White }`, the literal
`[Disc::Empty, Disc::Black]::List<Disc, 2>` is clean at one, two and three
elements. Written in *another* module as
`[Rules::Disc::Empty, Rules::Disc::Black]::List<Rules::Disc, 2>`, every element
is `E0714: list element has type `Disc::Empty`, but the list's element type is
`Disc``, and the resulting list is then `E0702` against its parameter — with the
argument's type printed as the widened `List<Disc::Empty or Disc::Black, 2>`.
The literal's element type was inferred as the *union of the singleton variant
types* rather than as `Disc`.

A module-qualified variant path used as a plain **argument**
(`Othello::same(x, Othello::Disc::Black)`) is clean; it is specifically element
position, specifically across the boundary.

The whole file layout is built around this. All `Disc` construction lives inside
`Othello`; `Main` and `Probes` build every position through
`Othello::from_codes(codes: List<Int, 64>)` out of Int square codes — 0 empty,
1 black, 2 white — and name players through `Othello::black()` / `white()` /
`empty()`. It costs the app nothing, and the doorway earns its keep anyway
(`probe(i)` is `from_codes(set_at(zeros(), i, 1))`, one line), but the constraint
is real and it is not written down anywhere else.

## 4 · `==` on a `data` sum has no `equals`, and a record holding one cannot derive `Equals`

`Disc::Black == Disc::White` is
`E0728: no method `equals` on type `Disc::White` — no trait implemented for it
declares `equals``. Adding `composes Equals` to the `data` declaration is
accepted and changes nothing.

`record Board composes Equals { cells: List<Disc, 64>, turn: Disc }` does not
even get that far: `E0711`, *"field `cells` has type `List<Disc::Empty or
Disc::Black or Disc::White, 64>`, which does not satisfy `Equals`"*.

So variant equality is written out:

```ck
fn same(a: Disc, b: Disc) -> Bool =
  match a {
    Disc::Empty -> match b { Disc::Empty -> true, _ -> false },
    Disc::Black -> match b { Disc::Black -> true, _ -> false },
    Disc::White -> match b { Disc::White -> true, _ -> false }
  }
```

Nine lines to say `a == b`, and every count, every legality test and every
evaluation in the app routes through them. It is this app's counterpart of
`fibonacci`'s verbosity findings. traits.md's auto-derive rule — *"auto-derive
when exactly one reasonable behavior exists"* — is met by a bare union with no
payloads: same variant is the only reasonable answer. Whether the table is meant
to reach a `data` sum at all is an owner call; today the `composes` clause is
accepted silently and produces nothing, which is the one outcome that is
certainly wrong.

Consequence for the app: nothing here compares two boards. Board equality is
never needed, because every property is stated as a *count* — `count_of`,
`legal_count`, `flips_at`, `census` — and a count is an `Int`.

## 5 · `==` on a `List` has no impl, but `Assert::equal` on the same two lists is clean

`xs == ys` on two `List<Int, n>` is `E0728`. `Assert::equal(xs, ys, "…")` on the
same two values resolves and typechecks. Two ways to compare two lists, one of
them available — and which one you get depends on whether you are inside a
`test fn` or not.

That split is why the app states its properties twice in two different shapes,
and the shapes are not a stylistic choice:

* `Probes.ck` compares lists directly where it wants to
  (`Assert::equal(extract_diag(inject_diag(zeros, blk)), blk, …)` is the
  injection round-trip stated as one line);
* `Main.ck` cannot, so every list property it checks is folded to an **Int**
  first — `Learn::block_matches` and `blocks_match` return 16,
  `off_diag_zeros` returns 48, `dominates` and `shifted_equal` return 8 — and
  the exit-code chain compares Ints only.

The counting witnesses are better assertions than a raw list comparison would
be (a count says *how many* coordinates agree, and 15-of-16 is a much more
informative failure than "not equal"), so the app is not worse for the
constraint. But it is a constraint, and the reason `Main` looks the way it does.

## Candidate capability cells

Findings 2, 3 and 4 are each a `(law, position)` cell the matrix does not carry
yet, and CLAUDE.md §3 asks for the probe to become a cell in the same commit as
the slice that leans on it. This app leans on finding 2 in every board write and
every weight update. Four drafts exist, verified against today's `ckc`:

| cell | outcome | status |
|---|---|---|
| `list_concat_bound_narrows_through_a_let_slot` | `codegen: Unsupported` | BROKEN — the front end narrows it; nothing emits it |
| `list_concat_bound_does_not_narrow_through_the_turbofish` | `typecheck: E0722` | BROKEN — values.md rule 3 says these are one operation |
| `data_variant_does_not_lift_to_its_union_across_a_module` | `typecheck: E0702, E0714, E0714` | BROKEN — the same literal is clean inside the declaring module |
| `data_sum_composes_equals_has_no_equals_method` | `typecheck: E0728` | OPEN — is the derive table meant to reach a sum? |

Landing them raises `CELL_COUNT` (and `BROKEN_CELL_COUNT`) in
`ck_driver/tests/capability.rs`, so they are an owner-visible change rather than
a drive-by addition.
