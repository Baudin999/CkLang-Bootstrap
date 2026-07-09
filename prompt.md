# prompt.md — session handoff & open decisions

Written 2026-07-09 for tomorrow's continuation. This replaces the prior contents.
It is the list of decisions still owed, not a log. What is settled is §1; the
**still-open questions are §2** — that is the part to act on.

## 1. Settled (context — do not re-litigate)

- **Doc architecture.** `plan.md` is the **root dispatcher** (goal + ordered slice
  sequence, the only doc that may cite a `plan_*` leaf). The `plan_*.md` files are
  **leaves**, never cited by other docs. **ist vs soll:** the plans are the future
  (soll); `docs/*` are what is implemented (ist); the plan wins on conflict.
- **Root leaves:** `plan_values_02`, `plan_literals`, `plan_show`, `plan_actor`
  (+ `plan.md`). Functional/superseded plans archived to `docs/old/`.
- **Build sequence (soll):** values_02 → function calls → traits → prelude
  (world value-types) → show → actors.
- **Pointer-free memory.** No heap, GC, or addresses. Every value (`String`
  included) is a `(position, length)` **offset** into the actor's fenced region;
  positions are relative, so a `send` is **one copy-and-rebase rule** — no
  codec-vs-copy split, no "pointer" exception.
- **Ring-fence.** An actor's region is a **compile-time bound**
  (`header + Σstate + mailbox + timers + Σ concurrency(R)×transient(R)`), never a
  measured high-water (`plan_actor §1a`).

  **Settled 2026-07-09 (evening):**
- **Bucket = `2^k`** (floor 2), not `16^k` — caps wasted capacity under 2×.
  `plan_values_02 §2` + examples and `plan.md` slice 1 updated.
- **Float precision is dropped as a value concept.** There is **no
  `f64<precision: N>` type** — precision is an **operation argument** (a
  compile-time const passed to the show/format operation). `plan_show` reframed
  (S4, §2, gate, sources).
- **No function pointers, no fn-typed values.** The only concurrency is
  actor-to-actor via receivers; intra-actor calls are ordinary (aggressively
  inlinable) direct calls. Actor `dispatch` is a **static tag → direct-call
  match**, never a `CallIndirect`. **This removes the LC8 gate** from
  `plan_actor §5`/Step 6 entirely.
- **Max concurrent calls per receiver.** Each receiver declares a
  `concurrency(R)`; that one number bounds **both** the ring-fence
  (`concurrency(R) × transient(R)` coexisting frames) **and** the stack depth
  (`concurrency(R) ×` call depth). Folded into `plan_actor §1a`.

## 2. Open decisions — the questions to answer

### A. Slice 1 (values_02)

1. **`[]::<T,N>` — coerce or originate?** §2a blesses the empty-list turbofish, but
   §1.4's coercion rule requires *same element type* (an empty list has none). So
   `[]::<Int,4>` **originates** a type, it does not coerce. Needs one sentence
   marking it the single origination case. — **Confirm; I'll edit.**

2. **`TY1-...:35` rewrite.** "no coercion between distinct integer widths" is wrong;
   it is IST, so it updates *as the values slice lands*. — **Draft the replacement
   now, or defer to the slice?**

### B. Slice 3 (traits) — needs a leaf written

3. **Operator-trait tier.** Confirmed needed: `Add` / `Ord` / **`Equals`** (not
   `Eq`), plus `Convert`, `++`, `pow`. None declared today. Needs a **traits leaf**
   (`plan_traits.md`?) that also draws the direct-to-instruction (closed `Primitive`
   set) vs via-trait (user PODs) line. — **Write the traits leaf next session?**

### C. Slice 4 (prelude / literals)

4. **CTFE scope for `from_literal`.** Folding `$12.15 → Money(1215)` at compile time
   needs to run CkLang in the compiler — **no such engine exists**. (a) bound
   `from_literal` to a foldable sublanguage (~50-line evaluator), or (b) lower to a
   runtime call for now. **Do not build a general const-interpreter.** — **Pick.**

5. **Generic literal engine timing.** Hand-claim the first few world-types
   (Color/Money/Geo) and verify the bounded-regex engine earns itself before
   building it. — **Agree to hand-claim-first?**

### D. Slice 6 (actors) — corrections owed in `plan_actor.md`

6. **`receive` binder fork** (Step 1): message type on the parameter
   `fn receive(msg: CounterMsg)` (the ordinary-`fn` end state) vs the current
   generic `receive<T>(msg)`. Gates Step 2. — **Your call.**

7. **Two anchor fixes still owed** (not yet applied): Step 5 points at the wrong
   crate — the `resolve()==Name` probes are in **`ck_driver/src/compile/{supervisor,
   kernel}.rs`** (and `ck_resolve/intrinsics.rs` already name-matches), not
   `ck_lower/*_facts.rs`; the fix is *deleting the ck_driver duplicate probe*. And
   Step 0 deletes a `uses` keyword that **does not exist** — rewrite to "confirm
   absence." — **Approve and I'll edit.**

### E. Cross-cutting

8. **Mechanize the anti-divergence arch-tests.** Both `plan_values_02` and
   `plan_actor` write the forbidden-branch check as *optional*. Per the quality
   stance it must be a **mandatory** error-level test in
   `ck_driver/tests/architecture/main.rs`, in the same slice. — **Confirm mandatory.**

9. **`transient(H)` analysis** (`plan_actor §1a`) — the sum-vs-`sum×N` per-`while<N>`
   distinction is the one open analysis before the bound is tight. The concurrency
   multiplier is now settled; this inner term is not. Not blocking.

## 3. Suggested order for tomorrow

Settle **A** (values_02 is slice 1, everything hangs on the coercion model), then
**B3** (write the traits leaf — slices 3/5/6 all lean on it). **D7**'s two
`plan_actor` fixes are cheap; land them early so the leaf is accurate. **C** waits
for its slice.
