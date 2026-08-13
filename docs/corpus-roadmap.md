# Corpus roadmap — the order the corpus drives development

The `tests/corpus/*` apps are the **development driver**: each one is the runtime
gate for a slice, and the compiler grows by making the next corpus app run
freestanding. This doc lists the corpus in that driving order.

It is a **view**, not an authority: the order comes from the per-app slice labels
in `src/rust/crates/ck_driver/tests/runtime_registry.rs` (`RUNTIME_TESTED`, the
runtime-coverage gate) and the slice ladder in [plan.md](../plan.md) (the ordering
authority) + [stdlib.md](stdlib.md) §8 (the FS cascade). When those move, this
follows.

Legend: ✅ = runs freestanding, gated by `tests/corpus_test_run/<app>/run.md`.
🔬 = the slice's gate is now a **capability cell** under `tests/capability/`, not
an app — the construct it drove is one (law, position) pair, so it is recorded in
the matrix and reconciled by `ck_driver/tests/capability.rs`. **⏳ STILL NEEDS TO
BE BUILT** = trap-gated or aspirational; the next apps to drive the compiler
forward.

A 🔬 row keeps its place here because the roadmap records the ORDER the compiler
grew, which does not change when a gate moves tree. What changed is where the
gate lives: an app that only ever asserted one exit code over one construct is a
cell, and the `run.md` essay that wrapped it is gone.

---

## Phase FS — the freestanding spine (no libc, no `ck_rt`)

| # | app | slice | drives |
|---|---|---|---|
| 1 | `freestanding_main` ✅ | FS1 | empty `fn main` → freestanding static ELF, exit 0 (trampoline, `_start`, `-nostdlib`) |
| 2 | `freestanding_write` ✅ | FS2 | `Sys::write` syscall intrinsic + per-OS table |
| 3 | `freestanding_log` ✅ | FS3 | the CkLang `StdoutLog` provider over `Sys::write` |
| 4 | `freestanding_mem` ✅ | FS4 | the Memory floor — `mmap`/`munmap` + machine-op load/store |

## Phase R2 / LC — the executor + lowering cascade (language, freestanding)

| # | app | slice | drives |
|---|---|---|---|
| 5 | `let_scalar_dependent_initializer` 🔬 / `let_log` ✅ | R2a | `let` bindings (value half + effect half) |
| 6 | `match_bool_scrutinee_literal_arms` 🔬 / `match_int_literal_arms_with_wildcard` 🔬 | R2b | `match` on `Bool` / `Int` (the branch primitive) |
| 7 | `match_bare_variant_tag_arms` 🔬 / `match_when_guard_falls_through` 🔬 | R2d | bare-variant arms + `when` guards |
| 8 | `let_record_destructuring_binder` 🔬 / `let_destructure_past_wide_field` 🔬 | R2c | irrefutable record destructure (incl. offsets past a wide `String`) |
| 9 | `with_update` ✅ | LC3 | `with` field-update (copy-override) |
| 10 | `match_variant_payload_binder` 🔬 | LC5 | payload variants as tagged records |
| 11 | `generic_id` ✅ | LC6 | monomorphization (turbofish-pinned) |
| 12 | `defer_runs_in_reverse_at_scope_exit` 🔬 | LC10 | `defer` (reverse order at scope exit) |
| 13 | `raise_trap` ✅ | LC10 | `raise` breaks the stack, `trap` by error type |
| 14 | `raise_crash` ✅ | LC10 | untrapped `raise` → crash, meta stream records why |

## Phase FS5-Arena / FS6 — arena + meta over syscalls

| # | app | slice | drives |
|---|---|---|---|
| 15 | `freestanding_concat` ✅ | FS5-Arena | first runtime `String` construction (the `Arena.ck` bump) |
| 16 | `arena_oom` ✅ | FS5-Arena | arena exhaustion → real `OutOfMemory` raise |
| 17 | `freestanding_crash_meta` ✅ | FS6 | `Meta.ck` wire record over `openat`/`write_bytes` |

## Phase MA1 — more language (loops, recursion, widths, bytes)

| # | app | slice | drives |
|---|---|---|---|
| 18 | `while_bound_condition_reads_memory` 🔬 / `while_bound_exceeded` ✅ | MA1.2 | bounded `while<N>` + bound enforcement (exceed = raise, no spin) |
| 19 | `for_over_range` 🔬 / `for_over_scalar_list_literal` 🔬 | MA1.2b | `for` over a range and a list literal |
| 20 | `fib_runs` ✅ | MA1.3 | `rec<N>` recursion executes |
| 21 | `u8_roundtrip` ✅ | MA1.4 | `::<U8>` byte store/load widths |
| 22 | `bytes_roundtrip` ✅ | MA1.5 | the pure-CkLang `Bytes` unit |
| 23 | `union_copy` ✅ | MA2a | a payload-union value crosses a call boundary by copy |

## Phase FS7 + the test floor — actors + testing

| # | app | slice | drives |
|---|---|---|---|
| 24 | `freestanding_actor` ✅ | FS7a/b | actor lifecycle + the 5-event meta stream in CkLang |
| 25 | `noop` ✅ / `assertions` ✅ | (lifecycle) | clean-lifecycle baselines |
| 26 | `soft_asserts` ✅ | P2.1 | non-fatal assert observations (continue, don't abort) |
| 27 | `record_fields` ✅ / `variants` ✅ / `lists` ✅ / `string_eq` ✅ | P2.2–P2.5 | value ops under `ckc test` |
| 28 | `mock_dispatch` ✅ / `mock_state` ✅ / `mock_mutate` ✅ | E2–E4 | effect-op → bundled mock, mock state read + mutate |
| 29 | `mock_two_tests` ✅ / `greeter_two_tests` ✅ | P2.6 | shared emission, isolated per-test mock state |
| 30 | `helloWorld` ✅ / `greeter` ✅ | FS8 | the reference apps run freestanding on the default stdlib |

## Phase MA3 — the concurrent runtime (mailbox, clock, scheduler)

| # | app | slice | drives |
|---|---|---|---|
| 31 | `mailbox_ring` ✅ / `mailbox_full` ✅ | MA3a | the bounded FIFO ring; full = raise (never backpressure) |
| 32 | `send_pending` ✅ | MA2c | `send` type-checks; transport is the honest compile-stop until MA3c-3 |
| 33 | `clock_tick` ✅ | MA3b | the timer queue delivers parked ticks (`fn main`-driven) |
| 34 | `clock_coalesce` ✅ | MA3c-0 | multi-period catch-up fires once + re-anchors |
| 35 | `receive_dispatch` ✅ | MA3c-1 | `receive<T>` slot lowering (tag → handler table) |
| 36 | `actor_state` ✅ | MA3c-2a | actor state persists across dispatches through the region word |
| 37 | `receive_recurs` ✅ | MA3c-2b | **the recurrence is messages arriving** — one send in, `self.send` from inside the handler, no `fn main` and no loop (was `scheduler_tick`, rewritten at T16 when the kernel it proved was deleted) |

## Phase MA — computational scale

| # | app | slice | drives |
|---|---|---|---|
| 38 | `primes` ✅ | (scale) | a 1,000,000 sieve of Eratosthenes over a `Memory` region |

---

## ⏳ STILL NEEDS TO BE BUILT — the next apps to drive the compiler

These are trap-gated (still failing today's front-end, declared in their
`trap.md`) or aspirational. They are the forward driving order:

- **`send` transport (MA3c-3, NEXT):** flips `send_pending` into a real enqueue
  and unblocks —
- **`counter`** — the first app where two actors *talk*: typed `send`/`receive`
  message exchange asserted over the meta substrate.
- **`config_di` / `config_di_ambiguous`** — effect → provider resolution
  (1 impl → auto, 2+ → config tie-break, 0 → error).
- **`calc`** — the raise-to-return boundary (`trap` at the boundary), the full
  two-lane error model.
- **`fibonacci`** — the recursion-bound annotation in a full app once its
  spelling lands.
- **`route`** — regular modules (`.ckh`/`.ck`), pure logic, header files.
- **`todo` / `todo_effect`** — a domain effect + a provider stack (`Sql`),
  authoring an effect and its mandatory mock.
- **`primes_actor` / `primes_actor_garage`** — actor-hosted computational scale
  (the drag-race entries).
- **`Bootstrap.ck`** (not a corpus app yet) — the app entry as CkLang **source**
  and the Supervisor reshaped into an **actor** ([bootstrap.md](bootstrap.md)).
  Lands under / beside the multi-actor apps above.
- **`snake`** — the north star: an MMO snake server, Raylib client, ~100 players
  ([north-star](../plan.md)). Until it runs, everything above is scaffolding.

## Not corpus apps (library units, diagnostics-only)

`stdlib/` (the live floor units) and `types/` have no `Main.ck` — they carry no
runtime obligation and are gated by diagnostics, not a runtime `#[test]`.

---

## References

- `src/rust/crates/ck_driver/tests/runtime_registry.rs` — `RUNTIME_TESTED`, the
  per-app slice labels this order is read from (the runtime-coverage gate).
- [plan.md](../plan.md) — the slice ladder (the ordering authority).
- [stdlib.md](stdlib.md) §8 — the FS build cascade.
- [tests/corpus/README.md](../tests/corpus/README.md) — what a corpus app *is*
  (real, complete, meaningful; `trap.md` is the ratchet).
