# Parked corpus apps

An app leaves this directory when it **checks clean AND runs**. An app that
stays does so for a **named reason that was reproduced**, recorded below so the
next agent does not re-derive it. A stale API call is never such a reason — that
is a bug in the app, and it gets fixed.

**Two apps remain: `route` and `todo`.** Every reason below was reproduced at
`cc21493f` (T16, 2026-08-12) and, where it is a fact about the compiler rather
than about the app, it is pinned as a machine-checked cell in
`tests/capability/`. **Read the cell, not this file** — the cells reconcile
against the compiler on every `cargo test`, and this file does not.

## What T16 did to this directory (2026-08-12)

It held four apps. This index gave a reason for two of them and said only that
the other two "were not part of this pass" — precisely the non-reason the rule
above forbids. (They carried `trap.md` files this file never referenced; see
below for what had happened to those.)

| app | outcome |
|---|---|
| `scheduler_tick` | **rewritten** → `corpus_test_run/receive_recurs` |
| `dummy_supervisor` | **retired** — thesis superseded, coverage relocated |
| `route` | **stays**, reason reproduced and CORRECTED (see below) |
| `todo` | **stays**, reason reproduced and corrected |

It also **deleted both `trap.md` files.** They were a third store of the same
facts, reconciled by nothing (`corpus_parked/` is swept by no gate — only
`tests/corpus/` is), and they had drifted: `route`'s declared a language defect
that does not exist, and `todo`'s named a diagnostic its own source no longer
emits. A trap that is really the app's own stale source is worse than no trap.
The reasons now live here, and the facts under them live as cells.

### `scheduler_tick` — rewritten, not revived

Its premise was a compiler-wired kernel: declare `mailbox: Region` + `clock:
Region` state fields, have the compiler install a ring and a timer table behind
them, and enter `Scheduler::run` after `spawn`. That implementation was deleted
at `4f918d37` and **none of it is coming back** — owner decisions D4/D7 make the
drive **per-actor** (each actor registers one `Floor::tick` in its own generated
`ck_start` and drains its own mailboxes), so there is no central scheduler to
hook and the back-edge is the OS timer.

But its own header stated the target it was written to prove:

> No `fn main` drives anything — the recurrence is MESSAGES ARRIVING.

That thesis is now **true**, and is exactly what the per-actor tick delivers. So
the app was rewritten against the runtime that exists rather than revived
against the one that does not: `tests/corpus_test_run/receive_recurs`, where
`Main` sends **one** message and the handler creates every subsequent arrival
with `self.send`. It is distinct from `clock_tick` (a hand-written drive loop)
and `tick_counts` (a hand-written `Floor::tick` in `fn main`) because the app's
whole text names no clock, tick, handle, interval or loop — and distinct from
`counter_inc` / `receive_many` because those pre-queue every message before the
child's first drain. The law is `tests/capability/self_send_recurs_in_handler`.

### `dummy_supervisor` — RETIRED (decision, T16)

Its thesis was that spawning is **two ordinary steps a supervisor performs by
hand**: allocate the actor's region, then run its `spawn` over that memory
(`Foo::Foo::spawn(region, id)`). The §2a/§5 model took **both** steps away from
the caller deliberately — `Actor::start::<M::A>()` acquires the region itself,
because the size is the actor's own calculated footprint and a caller sizing it
by hand owns a fact that is not its own; and the user `spawn` slot is
argument-less `ActorSpawn<T>::spawn(c)`.

All four surfaces it needs are **retired by design, not missing features**, and
each is now a cell rather than a claim in prose:

| what it needs | reproduced | cell |
|---|---|---|
| `Foo::Foo::spawn(mem, id)` | `E0301` cannot find `spawn` in data type `Foo` | `actor_slot_static_call_with_args` |
| `Mailbox::install::<Bar::Bar>()` | `E0301` cannot find `install` in module `Mailbox` | `mailbox_install_typed_retired` |
| the `state { }` block (+ `state.id`, `state with mut { … }`) | `E0105` ×7 — the member set is now `const`, `let mut`, `receive`, `test`, `fn` | `actor_state_block_retired` |
| `receive<Int>` | `E0307` ×2 — a scalar has no calculable value layout, and the payload law's copy-in at enqueue needs the record's shared ABI row | `receive_scalar_message_type` |

It also called `Floor::handle_at`, now `Floor::address_at` — a genuinely stale
spelling, and by itself never a reason to stay parked. It is recorded here only
so the retirement is not mistaken for one forced by rot.

**Where the surviving coverage lives.** Retiring an app must not retire what it
proved:

- an actor's state is a value in its own region, written at a known offset —
  `corpus_test_run/actor_state`, `actor_state_size`, `records_04`;
- an actor is born and its region seated — `corpus_test_run/spawn_births`,
  `counter`;
- a message crosses the boundary and dispatches to a slot selected by type —
  `corpus_test_run/send_lowers`, `counter_inc`, `receive_dispatch`;
- an actor started from anywhere, not just the root — `actor_grandchild`;
- a `spawn` body that stops its own instance —
  `tests/capability/stop_inside_spawn`.

Its `handoff.md` described a `Mailbox<T>` / `mailbox.send(id)` model that was
deleted at `4f918d37`; nothing in it is load-bearing today.

---

## `route` — a stdlib gap, and a lowering wall behind it

**The previous reason was WRONG, and that matters more than the app.** Its
`trap.md` said list patterns "do not reach match-arm position", citing the
E0079 cascade the app emits. They do. **List-pattern arms need the comma arm
separator** — without it the parser reads `[x, ..rest]` as an index expression
on the previous arm's value, which is the entire 98-diagnostic cascade the trap
was reading.

The trap was honest when written (`c448bbe2`, 2026-08-11). The cell that records
the comma — `tests/capability/list_cons_match_arm`, which spells the trap out:
"list-pattern arms need the comma… the same spelling every trapped algorithm app
uses" — landed **the next day** (`35e871cb`), and nothing reconciled the two.
That is the argument for the matrix and against a prose store, in one example.
T16 fixed the stale spelling in place (arm separators in `Parser.ck` and
`Route.ck`), which took the app from **98 diagnostics to 4**.

What is left, reproduced, is two things in the app plus one wall behind them:

- **`String.chars()` is not in the bootstrap stdlib.** `E0728`, "no method
  `chars` on type `String<64>`" — and since 2026-08-20 that is a cell rather
  than this sentence: `string_chars_view_has_no_method`, which is the rule this
  file states above ("each is now a cell rather than a claim in prose") applied
  to the one row that was still prose. Its sibling `String::from_chars` LANDED
  2026-08-19 (`tests/corpus/stdlib/String.ck`, cell `string_char_surface`), so
  the `E0301` ×4 this section used to record is gone and only the read half of
  the surface is missing. Both are flagged PROVISIONAL at every use site in the
  app's own header.

- **Four `EmptyString ->` arms are miscompiled** (lines 115, 181, 194, 262). A
  bare capitalized name in match-arm position binds a local instead of testing a
  type, so it swallows every scrutinee and `resolve_type` would answer
  `Malformed` for every input. The comment above `build_placeholder` states the
  intent the arm does not get. Cell:
  `a_bare_capitalized_match_arm_is_a_catch_all_binder`. Fix the spelling to
  `e: EmptyString ->` when this app is revived, or fix the resolver.

And behind it, one stage deeper: **list patterns parse but do not lower** —
`LowerError::UnsupportedMatch`, cell `list_cons_match_arm`. `Parser.ck` is a
recursive descent over `List<Char>` and every one of its eleven functions
dispatches on one, so building the string surface would move this app onto that
wall, not off it. **Revive when list patterns lower.**

Keep the app: it is **not** redundant with `corpus_test_run/route_parse`. That
one is the runtime half (match an incoming path against a pattern, span-based);
this is the compile-time half — pattern **string** to the typed `Route` AST of
`docs/http-routing.md`, which is the structure the compiler, the OpenAPI
emitter, the editor's endpoint inspector and AI tooling all consume. Deleting it
would delete the AST contract, not a duplicate.

## `todo` — the reply half of the actor model

`todo` is a request/reply store, and the reply channel is unbuilt. Every item
was reproduced standalone; each is now a cell.

1. **`sender` has no desugar target — decisive.** `E0307`, the compiler's own
   words: "`sender` has no replacement under the §2a desugar yet". All six of
   the store's reply sites are `sender.send(…)`, so nothing in the app works
   without it. The same probe surfaces a second law worth knowing before
   reviving: `E0316` — a send payload must be a module-qualified **constructor
   written inline**, never a forwarded local, because the desugar routes by
   reading the payload's own qualified head. A landed `sender` alone would not
   be enough. Cell: `sender_reply_in_receive`.

2. **A union message type is refused by the receive SLOT.** `ref.send(Cmd::Add(…))`
   reads the *variant* as the message type and rewrites to `ck_send_Add`, which
   was never generated — the receive set declares `Cmd`. `E0736` ×2 + `E0301`
   ×2. That is only the first wall: probed 2026-08-12, delete the sends and
   `receive<Cmd>` still fails with `E0307` ×2 (a union has no calculable value
   layout to copy into a mailbox block) + `E0728` (no `Receive` row for
   coherence to select on a union). One `receive` per VARIANT is the working
   spelling (`counter_inc`). Cells: `send_union_variant_payload`,
   `receive_union_message_type`.

3. **A generic message type stops at CODEGEN.** `fn receive<List<Todo::Task, 12>>(…)`
   used to emit `fn ck_send_Task, 12>(…)`, and the page below never parsed
   again. Fixed 2026-08-12 (`msg_ident`, `ck_load/src/desugar/msg_name.rs`): the
   generated symbol is now an identifier and the page parses and type-checks.
   The app still does not build — a generic named directly as the slot key hits
   Cranelift verifier errors, though a generic INSIDE a message record runs
   fine. Cell: `receive_generic_message_type` (`codegen: Backend`).

4. **The `Unit` literal `()` does not parse** — including in argument position,
   which is where the store's ack lives (`sender.send(())`). `E0048`.
   Documented in `docs/types.md:188`; the empty block `{ }` covers Unit-*valued*
   arm bodies, but there is no way to write the Unit **value**. Cell:
   `unit_literal_in_argument`.

5. **`Assert::any` is not in the bootstrap stdlib.** `E0301` ×2. Documented
   (`docs/assert.md:65`; `docs/compiler-level-testing.md:100` writes the exact
   shape this app uses), absent from `stdlib/Assert.ck`.

6. **A bodied actor `test { … }` block has no desugar target.** `E0307` — but
   note the spelling trap, which is a **correction** to the old trap file: the
   test block's member grammar still names `state`, the block form the actor
   body itself retired, so `todo`'s `let mut` spelling emits an `E0095` cascade
   instead and never reaches the honest E0307. Cell: `actor_test_block_bodied`.

**Revive when `sender` lands.** Items 1 and 2 are decisive on their own; 3, 4
and 6 outlive them.

## The two runtime holes found while reviving the others — both CLOSED (2026-08-11)

Kept as the record of what the parking was hiding; each now has a gate, so
neither can come back silently.

1. **A receive-less actor cannot be started.** The deleted root pump emitted
   `M::ck_drain(c.sup, h.id)` for every `let h = Actor::start::<M::A>()`, but
   `emit_runtime_fns` generated `ck_drain` only for an actor WITH receives, so
   starting a slot-less actor was `E0301 cannot find ck_drain in module M`.
   **Closed** by emitting the drain unconditionally: a receive-less actor has no
   mailbox, so its drain is the empty one, and it says so. (The pump itself is
   gone as of T13; the unconditional drain stays, because a module's published
   surface should not depend on who is asking.) Gated by
   `corpus_test_run/spawn_births`.
   Still open, separately: dropping the `let` to dodge the pump moves the
   failure to codegen — `Actor::start::<…>()` in *statement* position is an
   "unsupported Floor IR form". Nothing pins it yet.
2. **A child that `stop()`s inside its own `spawn` SIGSEGVs.** Stopping from a
   `receive` handler was fine; stopping during the birth released the region
   while the starter still held it. **Closed** at `67760b30` by minting and
   registering the id BEFORE the user `spawn` runs. Gated by
   `tests/capability/stop_inside_spawn.cktest`.
