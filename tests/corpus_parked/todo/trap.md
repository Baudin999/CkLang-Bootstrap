# Traps — todo (STILL PARKED)

This app is **not** in `tests/corpus/`, so nothing here is machine-reconciled —
the corpus gate sweeps `tests/corpus/` only. This file records what a 2026-08-11
revival pass established, so the next attempt starts from facts rather than from
the 2026-07 parking note.

The stale spellings are **fixed** (below). What is left is not rot: it is the
**reply half of the actor model**, which the compiler says outright it has not
built. Three of the four `E0307`s are the compiler naming its own gap.

## Why it stays parked — the reply half of the actor model

Every item was reproduced against the app; none is a spelling.

1. **`sender` has no desugar target.** `E0307: sender has no replacement under
   the §2a desugar yet (plan_actor_state.md §2a)`, the compiler's own words.
   `Tasks` is a request/reply store: every one of its six reply sites is
   `sender.send(…)` (docs/actors.md · "`sender` — the actor that sent the current
   message"). Nothing in the app works without it.

2. **A bodied actor `test { … }` block has no desugar target.** `E0307: a bodied
   actor test { … } block has no §2a desugar target yet`. `Tasks` carries one
   (an empty `test {}` is fine — `corpus/calc` has one).

3. **The send-routing desugar does not reach a `data`-union message.** A
   `ref.send(Cmd::Add(…))` rewrites to `Tasks::ck_send_Add(…)`, which does not
   exist — the generated `ck_send_*` fns are per message *type*, and `Cmd` is one
   type with three variants (`Add` / `Complete` / `Report`). Five `E0301`s.
   docs/actors.md:167 writes the union form (`CounterMsg::Get -> sender.send(count)`),
   and `corpus/counter` writes the one-record-per-message form that DOES route —
   so this is the union arm of a landed feature, not new surface.

4. **A generic message type breaks the generated send-fn's NAME.**
   `fn receive<List<Todo::Task, 12>>(…)` generates
   `fn ck_send_Task, 12>(cell: usize, …)` — the name is built by cutting the
   message type at its first `<`, so a generic type yields a broken identifier.
   `E0030` + `E0013`, and the file below it never parses. Multi-typed receive is
   docs/actors.md surface; this is a defect in the generator, not a gap.

5. **`Assert::any` is not in the bootstrap stdlib.** Documented
   (docs/assert.md:65; docs/compiler-level-testing.md:100 writes the exact
   `Assert::any(meta.events, (e: MetaEvent) => e is ActorSpawn { name: "Main", .. }, …)`
   shape this app uses), absent from `stdlib/Assert.ck`. Two `E0301`s, plus the
   `E0078`/`E0050`/`E0036` the unparsed predicate leaves behind.

6. **The `Unit` literal `()` does not parse** — in argument position
   (`sender.send(())`) as well as anywhere else. `E0048`. Documented
   (docs/types.md:188: *"the only inhabitant is written `()`"*); the empty block
   `{ }` covers Unit-valued arm bodies but there is no way to write the Unit
   *value* an ack sends.

Items 1 and 2 alone are decisive: `todo/` is a request/reply app and the reply
channel is unbuilt. Revive it when `sender` lands.

## Not a compiler gap — what was stale and is now fixed in place

So the next pass does not re-do it:

- **`items = items ++ [task]`** — there is no bare `=` reassignment in CkLang,
  by design (docs/actors.md; `corpus/let_mut_local`). Now `items.append(task)`
  and `next_id with mut (next_id + 1)`, the one mutation operator.
- **`state { … }` on an actor** — the re-architecture this app was parked FOR:
  an actor's state IS its actor-scope `let mut` bindings (`plan_actor_state.md`
  §1/§2), which is why the `state { }` fields resolved to nothing inside the
  actor's own `fn`s.
- **`Todo::Task` / `Todo::TaskErr` were private** — a regular module publishes
  exactly what its header declares, and `Todo` had none. Added `Todo.ckh`.
- **`fn receive<Cmd>(msg)`** — a receive binder is a typed parameter,
  `(msg: Cmd)`, like every other `fn` parameter (`corpus/counter`).
- **`Tasks::spawn()`** — an instance starts through the one generated
  lifecycle, `Actor::start::<Tasks::Tasks>()` (`plan_actor_state.md` §5).
- **`()` as a *pattern*** — the `Unit` member of a `Unit or TaskErr` reply binds
  by type, `u: Unit`, the same way the error arms bind theirs.
- **`-> String` on `render`** — bare `String` is `String<64>` and a rendered
  line is the title plus a four-character checkbox: `String<68>`.
- **`[]` at actor scope** needs its pin, `[]::<Todo::Task, 12>` (E0713).
