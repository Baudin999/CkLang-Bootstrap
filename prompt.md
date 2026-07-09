# prompt.md — session handoff & open decisions

Written 2026-07-09 for tomorrow's continuation. This replaces the prior contents.
It is the list of decisions still owed, not a log. Where we landed is summarized
first; the **questions are §2** — that is the part to act on.

## 1. What changed this session (context, not action)

- **Doc architecture settled.** `plan.md` is now the **root dispatcher** (goal +
  the ordered slice sequence, the only doc that may cite a `plan_*` leaf). The
  `plan_*.md` files are **leaves**, never cited by other docs. **ist vs soll:**
  the plans are the future (soll); `docs/*` describe what is implemented (ist);
  the plan wins on conflict and `docs/*` updates as a slice lands.
- **Root now holds** only the active slice leaves: `plan_values_02.md`,
  `plan_literals.md`, `plan_show.md`, `plan_actor.md` (+ `plan.md`). The
  functional/superseded plans were moved to `docs/old/` (counter, primes, snake,
  crate_seams, floor_drift, lowering_supervisor, values).
- **The build sequence (soll):** values_02 → function calls → traits →
  prelude (world value-types) → show → actors.
- **The memory model is pointer-free.** No heap, no GC, no addresses. Every
  value (`String` included) is a `(position, length)` **offset** into the actor's
  fenced region; positions are relative, so a `send` is **one copy-and-rebase
  rule** — no codec-vs-copy split, no "pointer" exception. The C++ vocabulary was
  struck from `plan_values_02 §4/§4a`, `plan_counter`, `CLAUDE.md`, `plan_show`.
- **Ring-fence added** (`plan_actor.md §1a`): an actor's region is a **compile-time
  bound**, not a measured high-water — `header + Σstate + mailbox + timers +
  max transient(H)`, every term bounded because the value types and loops are.

## 2. Open decisions — the questions to answer

Ranked by how much they block the build sequence.

### A. Slice 1 (values_02) — settle before implementing

1. **Bucket ladder: `2^k` or `16^k`?** `16^k` wastes up to 15/16 of capacity and
   fragments list/string types across the strict `fn` boundary; `2^k` caps waste
   at ≤2×. My recommendation: **`2^k`**. Flagged open in `plan_values_02 §2` and
   `plan.md` slice 1. — **Your call.**

2. **`[]::<T,N>` — coerce or originate?** `plan_values_02 §2a` blesses the empty-list
   turbofish, but §1.4's coercion rule requires *same element type* (an empty list
   has none). So `[]::<Int,4>` is not a coercion — it **originates** the type. Needs
   one sentence marking it the single origination case, or the "turbofish is always
   coercion" claim is false. — **Confirm the framing; I'll edit.**

3. **`docs/impl/type-system/TY1-...:35` rewrite.** You confirmed "no coercion between
   distinct integer widths" is wrong. It is IST, so it updates *as the values slice
   lands*. — **Want me to draft the replacement wording now, or defer to the slice?**

### B. Slice 3 (traits) — needs a leaf written

4. **Operator-trait tier.** You confirmed these are needed: `Add` / `Ord` /
   **`Equals`** (the real behavior trait — not `Eq`), plus `Convert`, `++`, `pow`.
   None is declared today. Needs a **traits leaf** (`plan_traits.md`?) that also
   draws the direct-to-instruction (closed `Primitive` set) vs via-trait (user PODs)
   line. — **Write the traits leaf next session?**

5. **`f64<precision: N>` home.** `plan_show.md` depends on declared float precision;
   it lived in the archived `plan_values.md` and is not in `plan_values_02.md`. Where
   does it belong — the traits leaf, or `plan_values_02`? — **Your call.**

### C. Slice 4 (prelude / literals) — settle before writing lex/parse

6. **CTFE scope for `from_literal`.** Folding `$12.15 → Money(1215)` at compile time
   needs to run CkLang in the compiler — **no such engine exists**. Options: (a) bound
   `from_literal` to a foldable sublanguage (~50-line evaluator), or (b) lower to a
   runtime call for now. **Do not build a general const-interpreter.** — **Pick (a)
   or (b).**

7. **Generic literal engine timing.** The bounded-regex DSL+engine only beats
   hand-written scanners at scale. **Hand-claim the first few world-types**
   (Color/Money/Geo) and verify the engine earns itself before building it. —
   **Agree to hand-claim-first?**

### D. Slice 6 (actors) — two anchor corrections owed in `plan_actor.md`

8. **`receive` binder fork** (Step 1, already surfaced in the leaf): message type on
   the parameter `fn receive(msg: CounterMsg)` (the ordinary-`fn` end state) vs the
   current generic `receive<T>(msg)`. Gates Step 2's parser change. — **Your call.**

9. **Step 5 points at the wrong crate.** `plan_actor §6`/Step 5 say the
   `resolve()==Name` probes live in `ck_lower/lower/*_facts.rs` — they don't. The
   real probes are in **`ck_driver/src/compile/{supervisor,kernel}.rs`**, and
   **`ck_resolve/intrinsics.rs` already name-matches** these. So the fix is *deleting
   the ck_driver duplicate probe*, not "folding into the registry" (already there),
   and the arch-test must scan `ck_driver`. Also **Step 0 deletes a `uses` keyword
   that does not exist** (no `b"uses"` arm) — rewrite it to "confirm absence." —
   **Approve these two edits to `plan_actor.md`?**

### E. Cross-cutting

10. **Mechanize the anti-divergence arch-tests.** Both `plan_values_02` and
    `plan_actor` write the forbidden-branch check as *optional* ("if you want it
    enforced"). Per the quality stance it must be a **mandatory** error-level test in
    `ck_driver/tests/architecture/main.rs`, in the same slice. — **Confirm mandatory.**

11. **`transient(H)` analysis** (ring-fence, `plan_actor §1a`) — the sum-vs-`sum×N`
    per-`while<N>` distinction is the one open analysis to design before the bound is
    tight. Not blocking, but it's the hard part.

## 3. Suggested order for tomorrow

Settle **A** (values_02 is slice 1 and everything hangs on the coercion model),
then decide **B4** (write the traits leaf) since slices 3/5/6 all lean on it. **C**
and **D** can wait until their slices come up, but **D9**'s two `plan_actor.md`
corrections are cheap and worth landing early so the leaf is accurate.
