# Actors

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what the compiler does today; the [capability matrix](../tests/capability/)
is the store, this section is the index into it.

---

## SOLL

### The actor is a runtime boundary and nothing more

Inside it, functions are just functions and state is just state. The boundary
adds exactly one thing: `receive`.

An actor is a `uniq` state region plus a set of ordinary `fn` slots the runtime
dispatches messages into — nothing the lexer, the parser or a Rust fact-table
needs to know by special shape. — `plan_actor.md:7-9`

**State is not a distinct construct.** It is the set of `let mut` bindings
declared at actor scope, governed by the same rule as a fn-local `let mut`.

> This file leads (owner, 2026-07-23): where any doc — `CLAUDE.md` included —
> says state is "passed to the functions," read *the region base* … reaching the
> handler, **not** a state value threaded across calls.
> — `plan_actor_state.md:24-27`

Per backend lock B16 the actor is the **only** mutable persistent state: no
statics, no globals, no thread-locals, no ambient context.
— `docs/decisions/decisions-backend-locks.md:38`

> **Owner ruling (2026-07-24) — there is no program scope; there are only
> actors.** — `plan_actor_state.md:518-519`

The Supervisor's registry lives in the Supervisor's own actor-scope `let mut`,
never a global cell.

### The desugar

`actor Foo { … }` desugars to a `record Foo` — the state, plus header, mailbox
and arena as ordinary fields — and a network of trait impls: a
compiler-generated `impl Actor<T>` (start/stop), a user `impl ActorSpawn<T>`,
and one `impl Receive<T, M>` per message type.
— `plan_actor_state.md:138-150,228-292`

`ActorRef<T> = { id }` is a plain POD identity, not a pointer.
(Renamed from `Handle<T>` — owner, 2026-07-23: "name things what they are.")
— `plan_actor_state.md:187`

### Send is enqueue; the tick is dispatch

The two are decoupled. There is no rendezvous, and a return value never crosses
an actor boundary — a reply is a second, one-way message.
— `plan_actor_state.md:558-575`, `plan_actor_networking.md:57-61`

Message types are declared **outside** the actor. Each receiver declares
`concurrency(R)` — the mailbox depth — as a tail clause after the effect row,
defaulting to 4, range 1–1024 (owner decision D2, 2026-08-11).

Dispatch cycles a ring of blocks: over-written, never freed. All blocks busy and
one more message arriving is a crash.

> Mailbox-full — DECIDED: raise, never backpressure (owner, 2026-07-02).
> — `docs/decisions/decisions-scheduler-model.md:159`

A parked message would be unaccounted state, and backpressure-as-buffering is
rejected outright: an elastic queue hiding overload is incompatible with the
model. — `docs/impl/memory-model/arenas.md:199-205`

### There is no scheduler loop

> Every actor with a `receive` set registers exactly one recurring tick in its
> own start, and drains its own mailboxes when that tick fires (owner decision
> D4, 2026-08-12). — `docs/actors.md` (superseded), `decisions-scheduler-model.md:90`

The `cycle`-based kernel scheduler was built and then **deleted whole**. The
scheduler, where one is spoken of at all, is an ordinary CkLang actor, not a
special floor unit with its own loop (owner, 2026-07-05).
— `docs/decisions/decisions-scheduler-model.md:8-18,282-284`

Run-to-completion per message: "yield" means the handler returned. No stack
switching, no continuation capture (owner, 2026-07-02).

An actor's **arena** is its bounded plex memory boundary: it cannot grow, it is
removed as one thing, and an actor once allocated never grows (owner ruling,
2026-08-13). Every transient inside it has a compiler-computed `(offset, size)`
— the slot model, with no runtime cursor and therefore nothing to reset between
dispatches. The older "per-dispatch reset to the post-state watermark" (lock B7)
described the cursor-era mechanism and is superseded. See
[sizes.md](sizes.md).

### Boot is declared, and executed by CkLang

> Boot is neither a compiler-synthesised prologue (Rust magic) nor author
> `fn main` code (new syntax): it is the DECLARED semantics of `Program.ck`,
> executed by `Bootstrap.ck` — CkLang running CkLang. — owner ruling #34,
> 2026-08-13

`Program.ck` declares the instances ([modules.md](modules.md)); `Bootstrap.ck`
starts them under the root Supervisor before the entry. Entry — `fn main` or an
actor topology — is an entry, **not a topology class**.

**The declared count is the law (#17).** `Program.ck` says how many instances
of each actor exist, and that number is exactly what the startup reservation
covers: `program_size = Σ actors` is computable because nothing joins the
program after it starts. A rostered actor type may not **also** be spawned
dynamically — that mix is REFUSED at check (#48), with the diagnostic naming
both the spawn site and the roster line; placement either retires or
generalizes the refusal.

The mechanism adds no surface and no grain: an entry shell writes one ordinary
call, `Program::boot(sup.id)`, and the loader replaces it with one
`Mod::ck_start(sup.id)` per declared instance — the same call the child-start
rewrite already makes inside an actor body. The roster is known at load time, so
the iteration is discharged before the program runs: nothing dispatches on a
runtime tag, and no widened `Floor::call_indirect` is involved.

**Two shells, one law.** `Bootstrap.ck` is the shell for an actor topology;
`BootEntry.ck` is the shell for an app with its own `fn main`. They differ only
in the tail — the second has no entry actor, so no `Meta::spawned` /
`Meta::despawned` lifecycle to frame — and the driver picks between them. For a
`fn main` app the shell CALLS that `fn main` (the `Program::entry()` site)
rather than being replaced by it, which is what makes the boot reachable for
this shape at all. Because the call crosses a module boundary, the entry is
public surface and its header must declare it: omitting that is **E0608**, not a
codegen failure.

The boot is **opt-in by declaration, never ambient**: a program declaring no
instances has the statement *deleted*, so its binary is byte-identical to one
built before the boot existed.

### Ending

An actor ends only through one of three explicit hard kills — self, spawner via
`ActorRef`, or supervisor. There is no drain and no idle-quiescence stop. The
program exits when the Supervisor's own registry empties.
— `plan_actor_state.md:402-428`

### Every size is calculable

```
actor_size   = header + sizeof(state)
             + Σ_R concurrency(R) × (block_size(R) + stack_size(R))
program_size = Σ actors
```

The seat model, #46(1): a receive's worst-case call chain is **one plex** with
its frames at prefix-sum offsets, and `concurrency(R)` duplicates that plex per
seat, so a seat costs its message block **plus** its compiled stack. Three
levels of one Σ law — instances ⊃ seats ⊃ frames.

— `CLAUDE.md` §4; the fuller form with the mailbox and transient terms is
`plan_actor.md:93-111`. Concurrency is *declared*, so both the region and the
stack are computable (owner, 2026-07-09) — `plan_actor.md:150-151`. See
[sizes.md](sizes.md).

### Purity

An actor that holds a wayward (an IO ring) is **UNPURE**: its contents vary with
time and are IO-coupled. Purity is restored at the send boundary, with zero new
mechanism (owner ruling, 2026-07-19). — `plan_wayward.md:70-92`

### Rejected by name

Ambient per-actor state reached by adopt/evict, a `CellBase`, or
"current-actor" reachability: **REJECTED**. — `CLAUDE.md` §4

---

## IST

### The dynamic start path is scaffolding, not the reservation law

A transient start exists in the bootstrap and consumes **no** roster id (#38).
That path is bootstrap scaffolding: the law is the declared count reserved at
startup (#17), and a rostered type that is also spawned dynamically is refused
at check (#48). **Retirement:** the placement family, which places every unit
by the one Σ-offset record law and then either retires or generalizes the
refusal (#43, #47, #48, #51 r2/r3). Do not read the dynamic path as design.

### Gates

| rule | gate |
|---|---|
| the killed supervisor topology stays dead | `architecture/actors.rs::r9_killed_supervisor_topology_stays_dead` |
| no page-local scan for spawn targets | `architecture/actors.rs::r10_no_page_local_scan_for_spawn_targets` |
| actor behaviour end to end | `ck_driver/tests/actor_behavior_run.rs` |
| lifecycle | `ck_driver/tests/actor_lifecycle.rs` |
| the timer table's size | `ck_driver/tests/timer_table_size.rs` |
| corpus actor apps | `ck_driver/tests/corpus_run.rs`, `tests/corpus_test_run/` |

### Cells

Declaration shape — `actor_three_receive_fns` · `actor_four_receive_fns` ·
`actor_helper_no_receiver` · `actor_test_block_bodied` ·
`actor_state_destructuring_binder` · `actor_state_block_retired` ·
`actor_slot_static_call_with_args` · `actor_parse_error_in_written_source` ·
`actor_shared_protocol_page` · `slots_sign_is_the_state`.

Receiving — `receive_concurrency_clause` · `receive_concurrency_out_of_range` ·
`receive_scalar_message_type` · `receive_union_message_type` ·
`receive_generic_message_type` · `receive_destructuring_binder` ·
`duplicate_receive_slot` · `unhandled_message_type` ·
`pure_receive_handler_still_takes_the_receiver` ·
`receive_handler_raise_is_reported` · `receive_handler_raise_from_helper_is_reported` ·
`receive_handler_stops_its_actor`.

Sending — `self_qualified_send` · `self_send_recurs_in_handler` ·
`send_payload_not_a_constructor` · `send_union_variant_payload` ·
`actor_mutual_send_cycle` · `actor_peer_message_literal_makes_the_cycle` ·
`cross_mailbox_arrival_order` · `actor_mailboxes_are_typed_and_disjoint` ·
`actor_mailbox_depth_is_per_receive`.

The ring and its fullness — `mailbox_ring_full_raises` ·
`actor_self_send_into_a_full_ring_raises` ·
`actor_self_send_chain_outlives_the_ring` · `ring_full_raises` ·
`ring_capacity_is_a_maximum` · `ring_fifo_round_trip` · `ring_write_cursor_cycles` ·
`ring_empty_read_raises` · `ring_multi_word_block` · `ring_probe_then_take` ·
`ring_dequeue_in_a_match_arm` · `ring_word_past_the_block_raises` ·
`mailbox_empty_dequeue_raises` · `mailbox_two_word_envelope` ·
`mailbox_narrow_slot_refuses_the_envelope` · `mailbox_full_names_its_slot` ·
`mailbox_install_raw_round_trip` · `mailbox_install_typed_retired`.

Slots — `slots_lowest_free_index` · `slots_claim_on_a_full_array_raises` ·
`slots_slot_past_the_capacity_raises` · `slots_word_past_the_message_raises` ·
`slots_stamp_order_across_the_array` · `slots_over_written_never_freed` ·
`slots_running_is_not_allocatable`.

Lifecycle and the tick — `stop_inside_spawn` · `despawn_slot` ·
`root_pump_self_stop` · `actor_handler_stop_ends_the_resident_batch` ·
`actor_drain_defers_a_self_send_to_the_next_tick` · `tick_registers_and_fires` ·
`tick_site_in_a_helper_fn` · `timer_table_is_one_per_program` ·
`timer_table_absent_without_a_tick` · `timer_table_capacity_is_sixty_four` ·
`timer_table_full_traps` · `project_tick_interval_default` ·
`project_tick_interval_override` · `project_tick_interval_too_small`.

The declared roster and its boot — `program_declares_actor_instances` ·
`program_empty_roster_declares_no_boot` · `program_instance_count_is_zero` ·
`program_roster_names_an_absent_actor` · `program_roster_actor_is_unqualified` ·
`program_boot_reaches_a_fn_main_entry` · `program_fn_main_entry_is_not_exported`.

Spawning — `spawn_binder_named_c_shadows_the_receiver` ·
`spawn_let_destructuring_binder` · `sender_reply_in_receive` ·
`fn_type_param_names_a_handler`.

---

## Open (owner)

- `timer_table_capacity_is_sixty_four` pins a hardcoded 64. That is
  **DET-3** on the determinism register: registration sites are statically
  enumerable, so the capacity is derivable from the program. The bound is an
  open owner decision. `plan_determinism.md` §1, §5.3
- The exact return shape of `Type::spawn(args)` per lifetime, how `Singleton`
  cardinality is enforced, and `Bound`'s parent-coupling semantics.
- Whether `ActorId`s should be unforgeable — deferred, not a v0 blocker.
  `plan_actor_state.md:496-498`
- Multiplicity is round-robin to start; fan-out is a later option, not the
  start. `plan_actor_state.md:594-600`
- Whether a call may hold `with`-state across a suspension point — the
  invariant is stated, the enforcement mechanism is open.
  `docs/impl/memory-model/arenas.md:177-180`
- Per-actor meta-mode override and dynamic subscription are v2.
- A roster larger than the Supervisor's 64 declared registry rows is still a
  runtime `Registry::Full` raise rather than a compile refusal. The roster is
  statically known and the bound is declared, so §1 says this should be a
  diagnostic; deriving the bound from `Supervisor.ck`'s own row declarations
  (never a second hardcoded 64) is its own slice.
- Undesigned, future direction: custom supervisor logic · dynamically or
  AI-spawned actors · message interception. Any such direction lands **inside**
  the reservation law or not at all (#17): a count the compiler can see before
  the program starts, never a run-time acquisition.
- Actor `uses` inheritance was **dropped** (2026-05-24); the provider-selection
  sub-question it raised was resolved and lives in [effects.md](effects.md).
