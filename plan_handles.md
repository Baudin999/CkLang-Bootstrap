# plan_handles.md — typed memory views: `Handle<R>` projection and the record doorway

**Status: DEFERRED (owner, 2026-07-17).** Designed and ruled, deliberately not
scheduled in the current pass — traits/operators/prelude are the critical path
and nothing there depends on this. The acute failure this design originally
targeted (silent offset corruption in hand-carved stdlib layouts) was killed on
2026-07-17 by the type-alignment work plus the stdlib-type-clean gate; what this
leaf settles is the remaining *ergonomic and manifest-typing* upgrade, to be
scheduled **after the actors phase** — because the actors phase replaces much of
today's hand-offset code with the compiler-computed ring-fence layout
(`plan_actor.md` §1a), and this slice must target only the layouts that
legitimately remain hand-authored.

It is not a log. It is the settled ruleset for one subject, stated once.

## 0. The one principle

A memory layout is a **checked declaration, never prose**. Today a stdlib unit
documents its header layout in a comment (`// [0] cursor [8] limit`) and spells
the offsets by hand at every access site; the compiler never reads the comment.
After this slice, the layout is a `record` and every access is projected from it
by **the one record-layout law** — the same law that lays out record values
(`plan_values_02` §4/§4a). Nothing is special-cased by name; no new keyword or
surface form exists; the pieces are `record` (exists), the turbofish pin
(exists), and `.field` access (exists), joined by one new generic rule.

## 1. Layer A — `Handle<R>` and offset projection (the law)

- `Floor::handle_at` gains a pointee pin: `Floor::handle_at::<R>(region, off)`
  returns a **typed handle** onto a POD `record R` at `off` within the region.
- **The projection rule (the one new generic law):** field access on a typed
  handle is offset projection — `h.cursor` is a typed handle onto that field,
  whose offset the compiler computes from `R`'s layout **as assigned by the
  record value-type law**. One source of truth for layout; the projection
  mirrors record-value field access exactly. A mistyped field name is a compile
  error (today a mistyped offset is silent corruption).
- Every existing scalar leaf is untouched: `Floor::load::<T>` / `store::<T>`
  consume a handle exactly as today. The floor ISA gains **zero** leaves and
  zero translation.
- Synthesis-only typing survives untouched: every type is pinned at its own
  site (`handle_at::<ArenaHeader>`, `load::<usize>`); nothing flows inward.

Worked example (the Mailbox worst case — `handle_at(mb, 32)` spelled 14 times
today):

```ck
record MailboxHeader { head: Int, tail: Int, cap: Int, width: Int, depth: Int }

let mbh   = Floor::handle_at::<MailboxHeader>(mb, 0::<u64>);
let depth = Floor::load::<Int>(mbh.depth);
Floor::store::<Int>(mbh.depth, depth + 1);
```

### 1a. Corrections baked in by the 2026-07-17 ruling

- **No `size_of` resurrection.** The original sketch spelled a stride as
  `i * Floor::size_of::<ClockEntry>()` — but `size_of` was deliberately deleted
  from the floor (a compile-time type width is never a runtime emission —
  `Floor.ck` header, locked). Stride arithmetic goes through the
  **const-parameter story** (`plan_parameters.md`; the OQ#25 `from_literal`
  const-eval fork), not a floor call. If the const story is not yet landed when
  this slice runs, strided access stays hand-spelled and only the fixed-offset
  headers adopt projection.
- **`Handle` becomes generic in `Floor.ckh`** — a floor-type surface change
  (today `newtype Handle = usize`, non-generic). The exact generic spelling
  (and whether a bare `Handle` alias survives for untyped floor plumbing) is
  settled at implementation time **as law text first**, before any code.

## 2. Layer B — whole-record read/write live in `Alloc`, NEVER in `Floor` (ruled)

A whole-record store expands to N scalar stores. That fails the floor's
mechanical test — `intrinsic.store` is **exactly one instruction emitted
verbatim** — so `Floor::store::<R>` for a multi-field `R` is the forbidden
compound and is **refused**. The capability lands one tier up, where the design
already put the typed doorway: **`Alloc::read<R>` / `Alloc::write<R>`**
(declared in `Alloc.ckh` today) accept a record `R`, expanded by the record
lowering law into per-field scalar `Floor::load`/`store` leaves — CkLang over
the floor, the sanctioned shape of generality. (Cross-module generic
monomorphization, the prior blocker for the doorway, landed 2026-07-17.)

This collapses the hand-framed multi-store bodies (e.g. `Meta.ck`'s emit
functions) into one record literal + one `Alloc::write`, deleting the manual
store-ordering discipline — the ordering becomes the law's job, checked instead
of promised.

## 3. Open question reserved to the owner (rule at scheduling time)

**Wire formats do not silently inherit the memory layout law.** `Handle<R>`
projection inheriting the record law's field-order/padding is correct for
*memory*. But `Meta.ck`'s emitted frames are a **protocol**; whether the
meta-stream wire format equals the in-memory record layout, or pins its own
explicit layout, is a separate owner decision — to be ruled before Layer B is
applied to any emit path that crosses the process boundary.

## 4. Depends on / feeds

- **Depends on (all landed 2026-07-17):** the total record lowering law; the
  cross-module nominal roster; cross-module generic monomorphization; the
  stdlib-type-clean gate (which keeps the interim hand-offset code honest until
  this slice runs).
- **Depends on (scheduling):** the **actors phase** landing first, so this
  slice's cleanup targets only the hand-authored layouts that survive the
  compiler-computed ring-fence.
- **Feeds:** the surviving stdlib layout code (`Mailbox`, `Clock`, `Meta`
  residue), and any future on-region data structure.

## 5. KILL (when scheduled)

The hand-spelled offset constants and their layout comments in the surviving
stdlib units — each replaced by a `record` declaration + projection. The slice's
arch-test: no stdlib unit both declares a header `record` and spells a raw
integer offset into the same region (the transitional mixed form is the
forbidden branch).
