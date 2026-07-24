# Handoff — the actor re-architecture (`slice-actors-pure` → `wip_v2`)

Owner-requested transition document (2026-07-24, end of the routing +
supervisor-as-actor session). Every claim below was machine-verified in the
writing session: gates run by the orchestrator first-hand, KILL-lists
grep-proven, the full suite exiting with exactly the one declared red.
`plan.md`/`plan_actor_state.md` are the law; this file is a witness, never a
blueprint. It is the ONLY sanctioned memory file (owner decision; no
MEMORY.md — ever). The previous revision (the actors-pure state/region
session) is git history — superseded whole.

## Where to work

`.worktrees/actors-pure`, branch `slice-actors-pure` — the actors pipeline,
ONE agent at a time (owner rule: never two agents on the same code). Every
slice commits on `slice-actors-pure`, then merges to `wip_v2` (main
checkout). `master` waits until actors are done. Agent pattern this session
(owner-tiered): implementation on Opus by default (CkLang is easy to write —
owner: "we do not need the brainpower of Fable for writing CkLang"), fresh
verifier per slice, orchestrator lands. Design-gated briefs (design → STOP →
owner call → implement) worked twice; keep them for design-touching slices.

## THE HEADLINE — routing landed; the Supervisor is an actor; counter counts to 5

- **The routing slice landed** (`4f918d3`): per-(actor,message) monomorphic
  enqueue primitives (`ck_send_M` — `Supervisor::send::<T,M>` realized),
  `h.send` sugar, one FIFO `Ring` per instance inside the actor's one region,
  bounded pump drain → static tag → `Receive::receive` over the instance
  region, program exit = empty registry → os_exit. Receive-less actors are
  transient (never registered; region released when spawn returns) — the
  lawful end for a spawn-only Main. KILL: Supervisor
  dispatch/adopt/evict/raise_word + sanction rows, `Scheduler.ck` whole
  (+`cycle` row — ratchet 9→4), `Mailbox::install` + `newtype Mailbox<T>`,
  the direct-call send path (an unrewritten `.send` raises spanned
  SendUnsupported). LOC: Rust +622 (the sanctioned lifecycle emitter
  `ck_load/src/desugar/lifecycle.rs` dominates), .ck −314.
- **The supervisor-as-actor slice landed** (`9ca6851`, owner R1): the
  program-global `ck_supervisor_cell` DIED — the registry base originates
  from `Supervisor::start()` inside the generated root `Actor::start` impl
  and travels as an ordinary value: a compiler-appended `sup: usize` field
  (mirrors `id`), `c.sup` everywhere, children inherit via the
  `ck_start(sup)` rewrite. `Actor.ck/.ckh` + `Bootstrap.ck` byte-identical —
  the niladic trait never changed. KILL: `supervisor_cell.rs` whole + the
  entire CellSeat/cells mark channel. Net Rust −4. Also: architecture
  scanner hardened (literal-interior fn-signature false matches dropped).
- **Suite (post branch-sync): 2 failing binaries.** `raise_trap_run` —
  DECLARED (pre-existing LC10 codegen gap — "unsupported Floor IR form" in
  defer/Panic::raise; owned by a later runtime slice). `stdlib_type_clean` —
  a MERGE-SEMANTIC REGRESSION under repair: syncing `wip_v2` into this
  branch (to pick up `counter_inc`) brought the traits-fill Show matrix
  (`Types.ck` +194) together with the routing slice's stricter settling
  (calls typed by the settled impl's return signature) for the first time —
  Show impls now red with E0722/E0702 String-width mismatches
  (`String<320/256/384>` returned/passed against declared `String<64>`
  surfaces). Both sides were green alone; the combination is not. A fix
  agent owns it; do NOT land the payload slice over this red. `counter_run`
  is GREEN: `ckc run tests/corpus/counter` prints `counted to: 5`, exits 0.

## NEXT: the payload slice (owner-reordered — the fundamentals first)

Owner ruling (2026-07-24): payload crossing and the tick are FUNDAMENTAL and
jump the queue. **The gate is the owner's hand-authored
`tests/corpus/counter_inc`** (committed on `wip_v2`, merged into this
branch): the message is a **sum type** — `data CounterMessage { Inc(Int),
Report }` in `Counter.ck` — NOT a record-per-message. As authored it is the
STARTING point: the send sites still write the empty pre-payload form
(`counter.send(Counter::Inc {})`) and `receive<Inc>` still increments by
`1::u8`; the slice evolves corpus + surface together so an actual `Int`
crosses the ring and the counter increments BY it (e.g. `Inc(2)` — sum-type
variant construction at the send site, payload consumed via `m` in the
receive). Owner requirements, explicit (2026-07-24, verbatim intent):
**(1)** the value passed to `CounterMessage::Inc` is ADDED to the counter
state value (`index with mut (index + m-payload)` — not `+ 1`);
**(2)** the agent AUTHORS a sibling corpus **`counter_inc_record`** whose
message is a record `Inc` carrying BOTH a `value` AND an `operation`
(add | sub | multiply — an or-union field), the receive applying the
operation to the state — that is the record-passing proof. Both corpora
green = the slice's gate. `counter_inc`'s two declared `E0301`s (its
trap.md) are the slice's KILL — ratchet trap.md to empty and land
`counter_inc_run` asserting the summed total. `data` is sugar (variants ARE records
under the hood), so the block-sizing law should be ONE law over the variant
payloads: per-receive rings, `concurrency(R) × block_size(R)` (message +
max transient, CLAUDE.md receive memory model), copy-in at enqueue, payload
delivery at dispatch (today only empty `M {}` routes; a payloaded M fails
typecheck at the generated dispatch literal — the honest staging to remove).
The landed rewrite requires module-qualified message construction in the
target actor's module (`Counter::Inc`/…) — the sum-type surface must
resolve the variant the same way; how a variant literal spells at the send
site (`Counter::Inc(2)`) is a design point the brief must settle from
`plan_literals.md`/`docs` before coding.

## The queue after payloads (owner-ordered, each a FRESH agent)

1. **The tick slice** — `Floor.tick` gets its emission (the one sanctioned
   non-1:1 grain); the bounded pump DIES (its KILL-list); drain becomes
   tick-driven; send observably decoupled from dispatch (meta-stream
   ordering proves it); a server-shaped actor stays live-and-idle.
2. **`explosion`** — stress corpus: mass spawn + cleanup with real payloads
   on a real tick (registry empties, exits).
3. **Shadowing migration** — E0311 error-level global; ~46 sites migrate
   (fixtures renamed away from stdlib names; OutOfMemory clash resolved by
   "name things what they are").
4. Parked-corpus revival sweep (`tests/corpus_parked/`, 40 apps, one at a
   time). Then raise_trap's LC10 gap. Then tests/effect-mocks. Then merge
   `wip_v2` → `master`.

## Owner rulings this session (recorded where they bind)

- **There is no program scope; there are only actors** (plan_actor_state.md
  §4 blockquote): Supervisor IS an actor started by Bootstrap; module-level
  `let mut` is a discouraged feature, never canon, never a design
  justification. The interim global cell was tolerated one slice and is now
  dead.
- **R1 approved**: `Supervisor::start()` lives inside the generated root
  `Actor::start` impl (Bootstrap's niladic call unchanged; children via
  `ck_start(sup)`); non-root `start` impls are generated-but-dead in emitted
  text — documented, accepted.
- **Trait-signature cascades REJECTED**: never change the shared `Actor`
  trait surface to thread values; the reserved `ck_*` rewrite namespace is
  the vehicle.
- **Fundamentals reorder**: payloads + tick before explosion/shadowing.
- **Model tiering**: orchestrator judgment stays on the top model;
  implementation Opus by default; Sonnet for mechanical; code-only agents
  with fresh verifiers stand.

## Also done this session (main checkout, not this worktree)

- `language.md` revised + expanded to the current law (7 new/rebuilt
  sections: goal/README pitch, Ross lineage + no-vtables stance, effects,
  DI-as-effect-graph, mailbox/Ring/Wayward, testing-in-language, ADR-style
  design rationale). Untracked owner file — do not git add.
- Research (reports in session transcript, decisions pending owner):
  semicolon verdict KEEP (`;` is the Rust-style value/statement
  discriminator; the grammar has only 4 collision tokens — Go-ASI viable if
  ever wanted); compiler-perf path to 10x on check (30 ms flat stdlib
  re-resolve → cached resolved-stdlib snapshot + `ckc serve` daemon +
  docker-trim; JIT fast path flagged as container-lock tension, owner call).
  **Perf WHY (owner): a local AI agent will be trained on CkLang via
  compile-run-feedback loops — compiler latency IS the training loop's clock
  speed.** Perf slices are not yet queued; the owner orders them when ready.

## Open/parked (with owners)

- `Supervisor::registry_bytes()` is a niladic fn, not a `const` (agent
  uncertain whether module-level const resolves in value position — trivial
  follow-up if it does).
- Payloads fail typecheck (staged, dies with the payload slice); pump
  stand-in (dies with the tick slice); `Target::send::<M>` round-robin +
  `h.stop()` handle sugar not landed (multi-instance concerns — need a
  type-identity mechanism deliberately not invented).
- §2a receiver-first PROSE vs trailing-receiver law (E0730) — owner note
  pending. R3 cap 552 ratchet-down opportunity. plan_units.md parked.
  Money Show call-site dispatch on tag-parameterised types (pre-existing).
  GPU/UI ledgers PROPOSED.
- Owner's untracked files in the MAIN checkout (meta.stream, c.txt,
  language.md, why-cklang-is-easy.md, tensor_cklang_micro_lm/,
  program_span.rs, ttt_train_report.sh) — DO NOT TOUCH, DO NOT `git add -A`
  in the main checkout.

## Pickup checklist

```
cd ~/Projects/CkLang/.worktrees/actors-pure
git log --oneline -5        # handoff → 9ca6851 (supervisor) → 4f918d3 (routing) → …
git status --short          # expect: clean
cd src/rust && cargo test -p ck_driver --test architecture   # 23/23
cargo test -p ck_driver --test counter_run --test actor_state_run --test fs8_default_run  # green
# the one declared red: raise_trap_run — pre-existing LC10, owned later
cat ../../tests/corpus/counter_inc/Counter.ck   # the payload gate — sum-type Inc(Int)
```
Then read `plan_actor_state.md` (the law; §4 owner blockquote) and dispatch
the payload slice per the NEXT section above.
