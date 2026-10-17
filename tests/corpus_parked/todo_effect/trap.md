# Traps — todo_effect

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

Generated with `ckc check --traps tests/corpus/todo_effect`. All five files
resolve and link with zero diagnostics — which is the whole of what the blocks
below assert, because the corpus harness reconciles the RESOLUTION closure only.
**Typecheck is a separate surface and this app is not clean there**; the
inventory is the last section of this file, re-measured 2026-08-18. An earlier
revision of this paragraph claimed the files "type-check with zero diagnostics",
and nothing ever machine-checked that claim.

**`actor X provides Effect` LANDED (slice 3c-i, 2026-08-13) and this app's
front-end gap closed exactly as this file predicted.** The parser used to know
the clause only as a **module** header (`mod Name provides Effect`,
docs/modules.md · "Provider modules"), so on an `actor` head it stopped at the
keyword and the rest of the file went unparsed — one `E0103` ("expected `{`
after actor header") plus the `E0013` cascade token behind it, and silence from
the body below. The actor head now takes the same clause production, and the
prediction held: **`TodoMem.ck` checks clean, with nothing behind those two
traps.** All five files are clean.

`TodoMem` is the production store, it is in-memory, and in-memory means state —
precisely the case docs/effects.md · "Module providers vs actor providers" hands
to the actor form: *"`actor X provides Effect` — providers that need their own
state, mailbox, or supervision."* A module cannot be one: a module-level
`let mut` is `E0013`.

**What is still missing is BELOW the front end, so this file cannot show it.**
`ckc check` does not run provider DI (that is the emit path), and the provider
table is still built from a module's **top-level `fn`s** — so an actor handler
that reaches actor state, which the desugar emits as a `TodoMemOps` trait
method with a trailing `c: TodoMem`, is not registered as an operation, and
there is nowhere for a call site to obtain the `c` to pass it. So this app
parses and type-checks but does not yet RUN, and it gets its runtime test when
the provider table learns actor ops and the instance can be addressed
(the actor-substrate slice). A receiver-FREE actor helper already registers and
dispatches today — see the capability cells.

(T7, 2026-08-11: was `2 × E0013` at `67, 2` — the desugar used to run over this
page's tree regardless of whether it parsed, and only the SECOND (desugared,
much-longer) parse's diagnostics survived, doubled by a since-fixed loader bug
that folded them in twice. The desugar now skips a page whose WRITTEN text does
not parse clean, so the parser's own complaint reports once each, at the real
line the author wrote.)

(That paragraph's prediction — "with the clause temporarily dropped, the whole
of `TodoMem.ck` checks clean" — is what landing the clause confirmed: the block
above is now empty and nothing was hiding behind it.)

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
  counter advances with `mut next_id with (next_id + 1)` — the one mutation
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

## Typecheck (8 errors, re-measured 2026-08-18)

Not reconciled by any harness — the trap blocks above cover resolution only.
Reproduce with `ckc sizes tests/corpus/todo_effect`.

```
E0718  Main.ck:49      no field `hint` on type `TaskErr`
E0702  TodoMem.ck:35   argument has type `i64`, parameter declared `u64`
E0728  TodoMem.ck:38   no method `append` on type `List<Task, 12>`
E0704  TodoMem.ck:42   expected a function, found `TaskErr::Full`
E0723  TodoMem.ck:45   unhandled variant `TaskErr::NotFound` in
                       `TaskErr::NotFound or Unit`
E0702  TodoMem.ck:46   argument has type `i64`, parameter declared `u64`
E0702  TodoMem.ck:48   argument has type `List<i64, 12>`, parameter declared
                       with type `List<Task, 12>`
E0701  TodoMem.ck:53   expected 1 argument, found 2
```

Four of the eight are shared with other apps and priced there:

- **E0718 / E0704 / E0701 — the `Error` mixin's contributed fields.** `e.hint`
  off a returned `TaskErr`, `TaskErr::Full("…")` as a constructor over the
  contributed field, and `TaskErr::NotFound(id, "…")` as a payload plus a
  trailing hint are three faces of one gap: a `composes Error` variant is not a
  constructor over `hint`, and `hint` is not a field on the value. `calc/trap.md`
  prices it in full; this app is the second witness and the only one that shows
  the two-argument form (E0701, "expected 1 argument, found 2").
- **E0723 — a returned `or` surface is not the surface the callee declared.**
  `Unit or Todo::TaskErr` widens into `TaskErr::NotFound or Unit` at the return
  and no longer matches the declared spelling. `calc/trap.md` §4, same shape.

The other four are this app's own:

- **E0728 — `append` is not a list method.** `List` has `filter` / `map` /
  `contains` / `len` / `++` today and no `append`. The "Not a compiler gap"
  note above prescribes `items.append(task)` as the correct spelling; it is the
  correct spelling and there is no impl behind it.
- **E0702 x2 — a bare integer literal at a `usize` slot.** `c.items.len() < 12`
  and its sibling on line 46 compare a length against an `i64` literal.
  Manifest typing means the literal does not adapt; the open question is which
  of the two a bare integer literal is meant to be at a `usize` slot.
- **E0702 x1 — `.map` loses the element type.** The closure returns a `Task`,
  and the element type is not carried through the method's return, so `mut … with`
  is handed a `List<i64, 12>` where a `List<Task, 12>` was declared. A defect in
  `map`'s signature instantiation, not in the app.
