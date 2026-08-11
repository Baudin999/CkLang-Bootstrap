# Traps — todo_effect

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

Generated with `ckc check --traps tests/corpus/todo_effect`. Four of this app's
five files are now clean end to end — the domain (`Todo.ckh`/`Todo.ck`), the
`TaskStore` effect and its bundled in-memory mock (`Store.ck`), and the app flow
plus its four `test fn`s (`Main.ck`) resolve, link and **type-check** with zero
diagnostics.

**One construct is left, and it is a real gap: `actor X provides Effect`.**
`TodoMem` is the production store, it is in-memory, and in-memory means state —
which is precisely the case docs/effects.md · "Module providers vs actor
providers" hands to the actor form: *"`actor X provides Effect` — providers that
need their own state, mailbox, or supervision."* The parser knows the clause only
as a **module** header (`mod Name provides Effect`, docs/modules.md · "Provider
modules"), so on an `actor` head it stops at the keyword and the rest of the file
is unparsed — hence one `E0103` ("expected `{` after actor header") and the
`E0013` cascade token right behind it, and no diagnostics from the body below
them.

(T7, 2026-08-11: was `2 × E0013` at `67, 2` — the desugar used to run over this
page's tree regardless of whether it parsed, and only the SECOND (desugared,
much-longer) parse's diagnostics survived, doubled by a since-fixed loader bug
that folded them in twice. The desugar now skips a page whose WRITTEN text does
not parse clean, so the parser's own complaint reports once each, at the real
line the author wrote.)

That body is not unknown, though: with the clause temporarily dropped, the whole
of `TodoMem.ck` checks clean, so the `provides` clause is the only thing between
this app and a run. When the parser learns the actor form, this block empties and
`todo_effect` gets its runtime test.

### Todo.ckh

```trap
```

### Todo.ck

```trap
```

### Store.ck

```trap
```

### TodoMem.ck

```trap
E0103: 12, 15
E0013: 12, 15
```

### Main.ck

```trap
```

## Not a compiler gap — what was stale and is now fixed

The 2026-07 parking hid ordinary rot behind that one gap; none of the following
is a compiler defect:

- **`items = items ++ [task]`** — there is no bare `=` reassignment in CkLang,
  by design (docs/actors.md: *"There is no bare-`=` reassignment carve-out"*;
  `corpus/let_mut_local`). The list grows with `items.append(task)` and the
  counter advances with `next_id with mut (next_id + 1)` — the one mutation
  operator.
- **`state { … }` on an actor** — the very re-architecture this app was parked
  for: an actor's persistent state IS its actor-scope `let mut` bindings
  (`plan_actor_state.md` §1/§2), which is why the `state { }` fields resolved to
  nothing inside `TodoMem`'s own `fn`s. The mock's `state { }` inside
  `Store.ck`'s `test { }` is untouched — that one is still the surface.
- **`Todo::Task` / `Todo::TaskErr` were private** — a regular module's public
  surface is exactly what its header declares, and `Todo` had no header. Added
  `Todo.ckh`; the impl half keeps only `mod Todo` (the domain is pure data).
- **`-> return e` / `-> ()`** — `return` is a statement and `()` does not parse,
  so a propagating arm is `-> { return e; }` and a Unit arm is `-> { }`; the
  `Unit` arm of a `Unit or TaskErr` match binds as `u: Unit`. A `for` loop is a
  statement too, so the arm that drains `lines` is block-bodied.
- **`fn render(…) -> String`** — bare `String` is `String<64>`, and a rendered
  line is the title plus a four-character checkbox: `String<68>`. Manifest typing
  means the signature says so.
- **`let mut items: List<Todo::Task, 12> = []`** — a bare `[]` has no element to
  synthesize from (E0713); it carries its pin, `[]::<Todo::Task, 12>`.
