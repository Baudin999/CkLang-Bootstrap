# CkLang — the documentation

One file per **subject**. Each is written in two sections and nothing else:

- **SOLL** — what the language intends. Every claim cites its authority: a
  locked decision, an active plan section, or an owner statement on record.
- **IST** — what the compiler does today. Behaviour is stored in
  [`tests/capability/`](../tests/capability/) and in the gate tests; an IST
  section **names** cells and gates and never restates their verdicts. A prose
  copy of a capability fact is a second store that goes stale the moment a slice
  lands.

If a subject file and a cell disagree, **the cell is right**. If you need a fact
no cell holds, probe it (`CLAUDE.md` §3) — and the probe becomes a cell.

**Do not confuse the two** (owner, `CLAUDE.md` §6). The rules that keep them
apart:

- **SOLL is the law, and the law is the MANDATORY RULE.** No shortcuts, no
  workarounds: all memory is reserved when the application starts, the runtime
  never allocates, and what cannot be proved is a compile error. A SOLL passage
  that blesses runtime allocation, a bump cursor, a magic capacity, or a "for
  now" is not a weaker version of the design — it is not the design at all, and
  it does not survive a sweep.
- **An IST fact is admitted only when it is LABELLED and carries a retirement
  pointer** — the ruling that condemned it and the plan or slice family that
  removes it. An unlabelled IST fact reads as design, and that is the duality
  these files exist to prevent.
- **Bootstrap scaffolding is never language surface** (#43). It is described
  where it helps a reader recognise it, and nowhere as a thing to build on.

### How to read a citation

- `Types.ck:216` · `Floor.ck:27` · `Operators.ck:29` — a **live** file. Open it.
- `docs/decisions/…` — a locked ledger. Open it.
- `#N` — a ruling from the historical `questions.md` (deleted 2026-08-15).
  The Five Laws in CLAUDE.md are the living law; the numbered deliberations
  live only in git history. Where a `#N` citation and a Law disagree, the
  Law wins.
- `plan_grammar.md` · `plan_sizes.md` · `plan_determinism.md` — the **active**
  plans. Open them.
- `plan_call_stack.md` (RULED, #46) · `plan_stdlib.md` (RATIFIED, #53) —
  **binding** plans; #46/#53 cite into them as law. Open them.
  `plan_othello.md` — the owner's ML side track, live.
- Any other `plan_*.md`, `slice_*.md` or `docs/impl/…` reference — the
  historical file the decision was *recorded* in. Those files were absorbed into
  this tree on 2026-08-13 and now live only in git history. **The dated owner
  decision quoted beside the citation is the authority**, not the file.

---

## Subjects

| subject | file |
|---|---|
| principles — the bets, the load-bearing decisions | [principles.md](principles.md) |
| syntax — the four symbols, the algebras, statements | [syntax.md](syntax.md) |
| values — records, tuples, `data`, `newtype`, coercion | [values.md](values.md) |
| modules — files, headers, visibility, the root units | [modules.md](modules.md) |
| traits | [traits.md](traits.md) |
| coherence — the key, uniqueness, selection | [coherence.md](coherence.md) |
| operators — `Operators.ck`, precedence, no associativity | [operators.md](operators.md) |
| literals — the literal DSL and `trait Literal<T>` | [literals.md](literals.md) |
| world types — `Color`, `Money`, `Geo`, the temporal set, the leaves | [world-types.md](world-types.md) |
| units — commissioned, unratified, unbuilt | [units.md](units.md) |
| actors — state, `receive`, the ring, the tick | [actors.md](actors.md) |
| networking — sockets, HTTP, routing, the wayward | [networking.md](networking.md) |
| effects — declarations, rows, mocks, providers | [effects.md](effects.md) |
| errors — errors as data, `trap`, `Panic`, diagnostics | [errors.md](errors.md) |
| the meta stream — assert and observability | [meta-stream.md](meta-stream.md) |
| sizes and memory — arenas, slots, the composition | [sizes.md](sizes.md) |
| the floor — intrinsics, the 1:1 test, `Floor.tick` | [floor.md](floor.md) |
| runtime and lowering — the pipeline | [runtime.md](runtime.md) |
| the standard library — the roster and its status | [stdlib.md](stdlib.md) |
| testing — the gates, the matrix, the ratchets | [testing.md](testing.md) |
| tooling — the driver and the editor | [tooling.md](tooling.md) |
| UI and reactivity — one model, three proposals | [ui.md](ui.md) |
| AI — the ML corpus and the training loop | [ai.md](ai.md) |

## Reference

- [`decisions/`](decisions/) — the locked decision ledgers. **Do not rewrite
  them**; a subject file may re-point at one, never restate it.
  - [`decisions-backend-locks.md`](decisions/decisions-backend-locks.md) — B1–B16
  - [`decisions-error-and-type-model.md`](decisions/decisions-error-and-type-model.md)
  - [`decisions-assert-model.md`](decisions/decisions-assert-model.md)
  - [`decisions-scheduler-model.md`](decisions/decisions-scheduler-model.md)
- [`errors/`](errors/) — one page per diagnostic code.

## Where truth actually lives

| question | answer |
|---|---|
| what may I do at all? | `CLAUDE.md` — the contract, and its MANDATORY RULE |
| what is the language for? | `CLAUDE.md` §0–§1, then [principles.md](principles.md) |
| what did the owner rule, and when? | `questions.md` — the ruling record, cited as `#N` |
| what does the compiler do **today**? | [`tests/capability/`](../tests/capability/) |
| what is being built right now? | `plan_grammar.md` · `plan_sizes.md` · `plan_determinism.md` |
| where is the work up to? | `handoff.md` |
| what is architecturally forbidden? | `src/rust/crates/ck_driver/tests/architecture/` |
| what does the language content say? | the root `.ck` units — the authored spec; `tests/corpus/stdlib/` is the loader-live copy |
