# Handoff — the actor re-architecture (`slice-actors-pure` → `wip_v2`)

Owner-requested transition document (2026-07-23, end of the actors-pure
session — the plan_actor_state.md execution run). Every claim below was
machine-verified in the writing session: gates run by the orchestrator
first-hand, KILL-lists grep-proven, the full suite exiting with exactly the
two declared reds. `plan.md`/`plan_actor_state.md` are the law; this file is
a witness, never a blueprint. It is the ONLY sanctioned memory file (owner
decision; no MEMORY.md — ever). The previous revision of this file (the
thirteenth session, slice-8/literals) is git history — superseded whole.

## Where to work

`.worktrees/actors-pure`, branch `slice-actors-pure` — the actors pipeline,
ONE agent at a time (owner rule: never two agents on the same code).
Sibling worktrees, all clean and merged: `ui-native` (UI plans + stones),
`traits-fill` (Show/units, merged), `gpu-research` (plan_gpu.md, merged).
Every slice commits on `slice-actors-pure`, then merges to `wip_v2` (main
checkout). `master` waits until actors are done.

## THE HEADLINE — actors are records; state persists; counter is ONE slice away

- **The desugar landed** (`bacf716`): `actor Foo {}` is sugar, expanded
  source-to-source at load (`ck_load/desugar.rs` — emitted CkLang text,
  re-parsed): `record Foo` (actor-scope `let mut` bindings → fields + id) +
  `impl ActorSpawn/Receive<T,M>/Ops` + generated `impl Actor<T>`. The
  slot-fn law is DEAD (actors.rs 805, slot_state, receive_set/actor_send/…,
  synthetic sender/stop, settle_mailbox_sends — grep-proven). −1,953 Rust.
  `state { }` at actor scope is retired (effect-mock tier survives).
- **The region law landed** (`6a02475`): record params cross BY REFERENCE
  (`by_ref` on the RecordLayouts row; FC-b frames still flattened);
  `c.f with mut` writes the region. Generated `start` mmaps + seats field
  init; `stop` munmaps. Gate: `tests/corpus/actor_state` (14+28→42 across
  two receiver calls over one region, container-proven).
- **Suite: 1350 green / 2 red, both DECLARED:** `counter_run` (the routing
  slice's target) and `raise_trap_run` (pre-existing LC10 codegen gap —
  "unsupported Floor IR form" in defer/Panic::raise; owned by a later
  runtime slice). `stdlib_type_clean` is fully GREEN (Bootstrap's E0301
  cleared with the desugar).

## NEXT: the routing slice (dispatched once already — brief is proven-shape)

Fresh Fable agent, CODE ONLY (no verification — owner directive), then a
fresh Opus verifier, then the orchestrator lands. The brief (self-contained,
worked once before the session ended; the agent had made zero edits):
plan_actor_state.md §3a/§4/§5/§8 steps 2/3/6/7 — the Supervisor registry as
its own actor-scope `let mut` (bounded tables, no Map machinery),
`Supervisor::send::<T,M>(id,m)` enqueue primitive + `Target::send::<M>`
round-robin sugar + ref.send/ref.stop, mailbox = rings over the landed
`Ring.ck` inside the actor's region, tick drain → static tag →
`Receive::receive(region, msg)`, program exit = empty registry → os_exit.
The four OLD Supervisor special forms (dispatch/adopt/evict/raise_word) and
their `architecture/floor.rs:104-148` sanction rows DIE with it (owner
ruled). Target: `ckc run tests/corpus/counter` prints `counted to: 5` then
exits; helloWorld keeps working (mind §3a: a spawn-only Main must lawfully
end — decide in the emitted text, document).

## The queue after routing (owner-ordered, each a FRESH agent)

1. Routing verify + land (above).
2. **Shadowing migration** — owner ruling: shadowing is NEVER legal; E0311
   (implemented once, reverted, reserved) lands error-level global; ~46
   sites migrate (test fixtures renamed away from stdlib names; the
   Types/Arena `OutOfMemory` clash resolved by "name things what they are").
3. **`explosion`** — new stress corpus: Main spawns an Explosion actor
   fanning out many particle actors; proves mass spawn + cleanup (registry
   empties, exits).
4. Parked-corpus revival sweep (`tests/corpus_parked/`, 40 apps — revive
   one at a time; most should work after counter). Then raise_trap's LC10
   gap. Then tests/effect-mocks. Then merge `wip_v2` → `master`.

## Owner rulings this session (recorded where they bind)

- plan_actor_state.md leads; delete the wrong actor code outright; red
  middles are commits (in-doc + this file).
- Naming: floor `Handle`→`Address` (never shortened), actor→`ActorRef<T>`
  — "name things what they are" (plan_actor_state.md §2a note).
- Never shadow; no stdlib-name reuse in fixtures (queue item 2).
- plan_actor_networking.md P1–P11 RATIFIED (in-doc ledger).
- UI: browser = v0 reference seat; one patch format, N transports; UDP =
  transport, Wayland = present — "split presentation/backend" (UR-P11
  RATIFIED in plan_ui_reactivity.md).
- Ring is first-class stdlib (Ring.ck); Wayward is a specialized Ring.
- Show matrix complete + R8 gate; units = plan_units.md design-only for
  now; every base AND world type gets Show.
- Agent hygiene: one agent per code area; big agents code-only with fresh
  verifiers; fresh agents per slice from here.

## Open/parked (with owners)

- §2a receiver-first PROSE vs the machine's trailing-receiver law (E0730) —
  doc/machine tension flagged at the desugar landing; owner note pending.
- R3 cap 552 ratchet-down opportunity (record_lower split left headroom).
- plan_units.md implementation (parked on debt #71 optional-capture folds +
  the `m` minutes/metres E0754 fork — owner call).
- Money Show call-site dispatch on tag-parameterised types lowers
  Unsupported (pre-existing; impls are real and type-clean).
- GPU (plan_gpu.md) and UI ledgers: all PROPOSED, awaiting ratification.
- Owner's untracked files in the MAIN checkout (meta.stream, c.txt,
  language.md, why-cklang-is-easy.md, tensor_cklang_micro_lm/,
  program_span.rs, ttt_train_report.sh) — DO NOT TOUCH, DO NOT `git add -A`
  in the main checkout (bitten once this session, amended).

## Pickup checklist

```
cd ~/Projects/CkLang/.worktrees/actors-pure
git log --oneline -8        # handoff → 6a02475 (region) → bacf716 (desugar) → …
git status --short          # expect: clean
cd src/rust && cargo test -p ck_driver --test architecture   # 23/23
cargo test -p ck_driver --test actor_state_run --test fs8_default_run  # both green
# the two declared reds: counter_run, raise_trap_run — expected until routing
```
Then read `plan_actor_state.md` (§4/§8 — the routing slice) and dispatch it
per the NEXT section above.
