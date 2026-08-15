# Sizes and memory

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what the compiler does today; the [capability matrix](../tests/capability/)
is the store, this section is the index into it.

Three files own parts of this subject and are **not** restated here:

- `CLAUDE.md` §1 — the one law and its four rules.
- [plan_sizes.md](../plan_sizes.md) — ACTIVE. The `sizeof` law, `T.size`, the
  adorned/structural split, the death list, the staging.
- [plan_determinism.md](../plan_determinism.md) — ACTIVE. The live-violation
  register (DET-1 onward) and its retirement.

This file holds the memory *model* those three operate on.

---

## SOLL

### What an arena IS — the terminology law

> **Owner ruling, 2026-08-13.** An **Arena** is a bounded **plex memory
> boundary** around a computational unit — an actor, or a freestanding `main`.
> It **cannot grow**. It is **removed as one thing**. An actor, once allocated,
> never grows. That is what makes it 100% deterministic.

The word does **not** name bump allocation. Bump allocation is not a CkLang
concept and must never be documented as one. Where you find a cursor advanced by
a running program, you are reading a registered violation, not a design — see
"the cursor is not the model" below.

Isolation is **structural**: there are no raw pointers and no pointer arithmetic
with which to escape the boundary, so nothing is policed at run time.
— `docs/impl/memory-model/arenas.md:13-20` (locked 2026-06-30)

The mental model is 1960s static allocation, a FORTRAN common block:
`let foo: u16 = 12` does not allocate. It **names a slot** whose
`(offset, size)` the compiler already knows.
— `docs/impl/memory-model/arenas.md:32-36`

The lineage: Erlang's per-process heaps give isolation and cheap wholesale
death; FORTRAN static allocation gives the layout property. CkLang keeps
per-actor isolation, replaces GC with structural reclaim, and replaces the heap
with computed layout. — `docs/impl/memory-model/arenas.md:65-69`

### The slot model is the only model — the cursor is not

> **Owner ruling, 2026-08-13 (DET-6 RULED).** The slot model only: **every
> transient gets a compiler-computed `(offset, size)`. No runtime cursor,
> ever.**

This settles the question `plan_determinism.md` §5.1 raised. A threaded cursor
defended as "compile-time bounded" is not an exception; neither is a
reset-per-dispatch one.

Consequently the language has exactly **one reservation**: the memory of one
actor or one freestanding `main`, taken once when the application starts and
never again. Nothing else: no scratch acquisition, no per-call region, no
cursor threading. Every value below that boundary is a compiler-placed
`(offset, size)` — and a declared instance's location is a compile-time fact,
a number the compiler knows, never a runtime handle (#43).

> **IST — bootstrap scaffolding, never design.** `Alloc.ck`'s scratch call
> sites (`Clock.ck`, `Bytes.ck`, `Time.ck`) and `Arena.ck` — the running bump
> allocator with its hardcoded `65536` and its `OutOfMemory` raise — are the
> cursor-era mechanism, registered as **DET-1**, the headline live violation.
> They are a registered violation, and no reader may take either as a design.
> **Retirement:** TEMPORARIES PLACEMENT, which #49 moved to the front of the
> global queue — its endpoint is `Arena::alloc` with no caller, `Arena.ck`
> deleted whole, and every condemned site retired. The condemned table NEVER
> grows (#49). → [plan_determinism.md](../plan_determinism.md),
> [plan_sizes.md](../plan_sizes.md)

### Three levels of one Σ law — instances ⊃ seats ⊃ frames

> **The seat model (owner re-cut, #46(1)).** Every stack size is compiled: a
> receive's worst-case call chain is **one plex**, its frames sitting at
> prefix-sum offsets, and `concurrency(R)` duplicates that plex once per seat.
> Three levels of one Σ law — instances ⊃ seats ⊃ frames — with no new law at
> any tier.

Locked 2026-06-30 and never stale: the per-entry concurrent in-flight calls are
a fixed set of identically shaped seats, each holding one such frame plex.
Occupancy is a bitmap; "clean and reuse" is clearing a bit; **fragmentation is
impossible by construction**; dispatch cycles the seats, over-written and never
freed (`CLAUDE.md` §4). The count is declared, so the term is computed, not
observed. — `docs/impl/memory-model/arenas.md:171-175`

### Recursion is priced by its declaration

`fn rec<N> name(...)` reserves `N + 1` frames — the initial call plus `N`
re-entries. A non-recursive `fn` is depth 0, one frame. A cycle (an SCC of more
than one function) must have at least one member declare `rec<N>` — `E0901`
otherwise, and `rec<N>` on a non-recursive `fn` is `E0902`. A cycle is priced
`Σ(cycle frame sizes) × (max Nₖ + 1)`.
— `docs/impl/memory-model/arenas.md:94,116-128`

### Overflow is one concept at three boundaries

| boundary | what happens |
|---|---|
| call stack | `Panic::raise(StackOverflow)` — a defect |
| seats | every seat busy and one more message arrives → crash, supervised (`CLAUDE.md` §4, #46(1)) |
| mailbox | the ring is full and `send` raises at the sender |

The older wording for the middle row — "declared policy: scale out, or crash
and supervise" — is superseded: a seat count is **declared**, and a declared
count does not grow while the program runs (#17). There is no scale-out
boundary policy, only the declared number and the crash past it.

> **Backpressure-as-buffering is rejected.**
> — `docs/impl/memory-model/arenas.md:199`

An elastic queue hiding overload is incompatible with the model. Saturation is a
first-class observable event landing on the caller as a value.

### Crossing boundaries

Send is serialize → transmit → deserialize (lock B14): only immutable values
plus tags and `ActorId`s cross; zero-copy is deferred. A `fn` boundary crosses
by value as an ordered word sequence — see [values.md](values.md).

Loop arena sizing is priced by the declared bound × N (lock B15);
iteration-local slot reuse (escape analysis) is **deferred** (owner, 2026-07-03).

Backend lock B7 — "per-dispatch arena reset to the post-state watermark" —
describes the cursor-era mechanism. Under the 2026-08-13 slot ruling there is no
cursor to reset; the lock is superseded in substance and is recorded here so the
next reader does not implement it.

### The region's address is not a value

> **IST — DET-9 (owner-confirmed, 2026-08-13) — LIVE.** `Floor::mmap`'s ASLR base is
> program-observable through `Region.offset` as an ordinary `usize`, so a *pure*
> program can return a nondeterministic result.

This is an execution-determinism violation, registered in
[plan_determinism.md](../plan_determinism.md). Its row there is the store; do not
restate its status here.

### A type name in value position denotes its attribute record

> **Landed 2026-08-13** (`plan_sizes.md` §1.3, decisions E and F). The whole
> amendment is one line, and it adds no operator, no keyword, and no new
> resolution order.

A declaration's brace block **is a record**. `bits` / `signed` / `float` /
`size` are its fields, so `u64.size` is ordinary field access on an ordinary
record and `.` keeps its exact [syntax.md](syntax.md) definition — "member
access on a **value**, reads a member's value". `.` already reads members off
compile-time values (`Floor.ck`'s `address_at` over an injected `Region`).

Four consequences, all of them things the language already did:

1. **Shadowing is the resolver's existing order**, unchanged: local →
   module scope → project-global nominal, the same chain the ambient `sizeof`
   rides. Leaf names are lowercase, so a local *can* collide — and when it
   does, the local wins. A program that never heard of type attributes cannot
   be broken by them.
2. **`.bits` and `.size` answer different questions.** `.bits` is the declared
   machine width; `.size` is the derived byte footprint. `u64.bits == 64` and
   `u64.size == 8`; `bit.bits == 1` and `bit.size == 1`.
3. **The field set falls out of the declaration, never out of a name.** A
   declaration carrying a machine-attribute block exposes the three attributes
   it declared; every declaration exposes the derived `size` (decision G).
   So `Person.bits` is refused for exactly the reason `Person.nonsense` is —
   the ordinary unknown-field **E0718** — with no leaf-only arm, no new code
   family, and nothing per-type.
4. **`.size` is one query with two surfaces.** `sizeof::<T>()` and `T.size`
   lift `T` through the same lift and fold it through the same law, so
   decision G's `sizeof::<T>() == T.size` is an identity rather than a
   coincidence. A `.size` the compiler cannot discharge is a **compile error**,
   never a reported number (`CLAUDE.md` §1 rule 1).

The attribute block accepts only decimal literals today; const expressions in
it are `plan_sizes.md` surface 1c.

### Every printed size carries its unit

> **Owner ruling, 2026-08-13** (`questions.md` #10). Diagnostics and queries
> **always print sizes with an explicit `B` suffix, never a bare number.**

This is the reporting half of the §1.2 units law, adopted ahead of units
themselves: when `docs/units.md` lands, `.size` returns `DataSize` (base unit
bytes) and every size in the language carries its dimension, prints as `8 B` /
`1 KiB`, and refuses to add to a `Distance`. Until then the suffix alone buys
the uniformity-and-visibility the owner asked for, with zero renames and no
`/8` at the backend. It covers the memory-footprint surfaces — the `sizes`
query, the `--mem` arena report, and any diagnostic naming a footprint. It does
**not** cover machine-readable declaration syntax (`binary_max: N` round-trips
through a parser), byte *offsets*, or wire-protocol frame lengths.

### The composition

```
actor_size   = header + sizeof(state)
             + Σ_R concurrency(R) × (block_size(R) + stack_size(R))
program_size = Σ actors
```

The seat term is #46(1)'s: a seat carries its message block **and** the
compiled worst-case call stack of the handler that owns it, and `concurrency(R)`
is the seat count. `stack_size(R)` is the deepest bounded chain rooted at `R` —
a compiled number, never a run-time observation.

A function's size is its frame plus the recursive size of the call stack below
it; a module's is Σ over its declarations. All of it is Σ and max over `T.size`
— no new law at any tier (`plan_sizes.md` §1.4).

### The grain is a source decision

The word grain of a `Region` walk is chosen in `.ck` source, not by the
compiler. Measured 2.16–2.72× on the corpus. — `plan.md:396-422`

### The fence

`slot_size × slot_count ≤ region.size` is true by construction at every IO
boundary. — `plan_wayward.md:49-55`

---

## IST

### Queries

`ckc sizes <dir>` reports the compile-time-computed size of every declaration —
records, actors (state / call stack / mailbox), `data`, `type`/`newtype`, and
each `fn`'s frame plus deepest call chain. `--json` emits the machine-readable
tree. `ckc run --mem` prints **and gates** the entry actor's calculated arena
size against a measured run. The measurement is a **proven-dead backstop**
against a bug in the compiler's own bound arithmetic (`CLAUDE.md` §1 rule 2),
never the proof: the proof is the compiler's number.

A type with no static bound is reported **as** unbounded and never given a
number. That report-instead-of-refusal is **DET-2** on the determinism register,
and retiring it is `plan_determinism.md` §3's own work.

### Gates

| what | gate |
|---|---|
| `ckc sizes` / `--mem` / exit code, frozen byte for byte per corpus app | `ck_driver/tests/sizes_pin.rs` + `tests/sizes_pin/` |
| the size query's shape | `ck_driver/tests/sizes_query.rs` |
| the timer table's computed size | `ck_driver/tests/timer_table_size.rs` |
| store/load widths follow the declared leaf | `ck_driver/tests/store_load_width.rs` |
| recursion bounds (E0901/E0902) | `ck_driver/tests/recursion_check.rs` |
| the ABI path selects on shape, never a type name | `architecture/main.rs::r5_abi_path_selects_on_shape_never_a_type_name` |
| the deleted union arena-copy path stays dead | `architecture/main.rs::r6_deleted_union_arena_copy_path_stays_dead` |

Membership of the sizes pin is **structural** — every directory under
`tests/corpus/` — so a new corpus app cannot silently escape it.

### Cells

Bounds as maxima — `list_bound_is_a_maximum` · `ring_capacity_is_a_maximum` ·
`list_size_field` · `list_rest_binder_narrows_the_bound` ·
`concat_computes_the_result_bound` · `concat_computed_bound_over_size_max` ·
`list_concat_mixed_bounds`.

Descriptors — `descriptor_list_len` · `descriptor_list_len_empty` ·
`descriptor_list_len_in_record_field` · `descriptor_list_len_across_fn` ·
`descriptor_string_len` · `empty_string_descriptor_len` ·
`descriptor_newtype_float_pair`.

Capacity edges — `timer_table_capacity_is_sixty_four` · `timer_table_full_traps` ·
`timer_table_is_one_per_program` · `timer_table_absent_without_a_tick` ·
`slots_slot_past_the_capacity_raises` · `list_index_past_the_written_length` ·
`list_fn_drop_past_the_length`.

Type-attribute access — `type_attribute_size_of_a_leaf` ·
`type_attribute_bits_of_a_leaf` ·
`type_attribute_signed_and_float_of_a_leaf` ·
`type_attribute_size_equals_sizeof_at_the_base` ·
`type_attribute_size_of_a_record_is_structural` ·
`type_attribute_size_of_a_data_prices_its_tag` ·
`type_attribute_bits_of_a_record_is_refused` ·
`type_attribute_unknown_member_is_refused` ·
`type_attribute_is_shadowed_by_a_local`.

Type-member projection (`T::M`, a different law) —
`type_member_of_a_record_lifts_to_unknown` ·
`type_member_of_a_record_is_captured_by_a_like_named_nominal`. These two pin the
`T::M` hazard that `plan_sizes.md` Stage 1b closes.

---

## Open (owner)

Every open decision on this subject lives in the two active plans:
`plan_sizes.md` §5 (the fate of `trait Sized`, units, the derived tag, whether
`ClifRepr::of_leaf` stays Rust, Stage 1b as its own slice) and
`plan_determinism.md` §5 (the `Alloc.ck` doctrine call, the refusal door, the
tick-table bound, the diagnostic code family, trap justifications).

DET-6 is no longer open — it was ruled on 2026-08-13 (above).

Not covered there:

- The call-slot overflow policy and what a full-mailbox `send` does at the
  language level. `docs/impl/memory-model/arenas.md:212-221`
- Handle representation width; per-message event sampling; determinism under
  multi-carrier scheduling.
  `docs/impl/memory-model/determinism-and-observability.md:69-82`
  (The "per-allocation sampling" half of that source question is **moot** under
  the DET-6 slot ruling: there is no run-time allocation to sample.)
- Oversized actors and out-of-line large values — pending, and never a managed
  heap. `docs/impl/memory-model/arenas.md:239-257`
