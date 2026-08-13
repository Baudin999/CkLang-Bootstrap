# ml_othello — transferred learning, provable, in integers

The corpus's first ML entry with **no `Alloc`, no `Floor` and no `Region`**:
Othello's rules, an integer square-value learner, and a diagonal-block
**transfer-learning experiment**, written entirely in records, `data` sums and
bounded lists. The question it answers: *can the integer-native ML do
transferred learning — extract a learned feature from one model, put it into
another model, and make that model learn faster — and can the win be PROVED
rather than observed?* Yes, and the proof is the point of every file here.

## What we did

1. **The rules** (`Othello.ckh` / `Othello.ck`). Full Othello over
   `data Disc { Empty, Black, White }` and
   `record Board { cells: List<Disc, 64>, turn: Disc }`: the bracket rule as a
   `rec<8>` ray walk, flipping, passing, game end, disc counting, and greedy
   self-play under a weight table. Geometry is shift-and-mask (`i >> 3`,
   `i & 7` — 8 is a power of two, so the shift IS the divide). Every bound is
   derived, not chosen: 64 squares, 8 directions, ≤ 6 interior squares per ray,
   ≤ 122 plies. No float, no `/`, no `%` anywhere in the app.

2. **The training** (`Learn.ckh` / `Learn.ck`). Model A — a `List<Int, 64>`,
   one weight per square — learns the classic Othello **static square-value
   table** (corners 64, X-squares −64, edges mild, interior near-neutral) from
   the 64 one-hot probe boards. The table is **log-quantised** (every entry
   ± a power of two) and the update is a shift, not a divide:

   ```
   w[i] := w[i] − half_away(w[i] − v[i])      // half_away = halve, rounding AWAY from zero
   ```

   One-hot probes make the design matrix the identity, so the 64 coordinates
   decouple and each residual **halves exactly** every pass
   (`2^m → 2^(m−1) → … → 1 → 0`). The whole loss curve is therefore a closed
   form — `L_A(k) = Σ_i (|v_i| >> k)²` — that a reader can compute by hand
   before any compiler runs:

   | pass k  | 0     | 1     | 2    | 3   | 4   | 5  | 6 | 7 |
   |---------|-------|-------|------|-----|-----|----|---|---|
   | `L_A(k)`| 41692 | 10420 | 2600 | 648 | 160 | 40 | 8 | 0 |

3. **The transfer** (`Learn.ck`, raced in `Main.ck`). The experiment the entry
   exists for — see the next section.

## How the transferred learning works

**The feature is the two long diagonals.** `Diag16` is the 16 squares
`(r, r)` and `(r, 7 − r)` — disjoint, because an even board has no centre
square. They are not an arbitrary block: they carry **all four corners**
(0, 7, 56, 63) and **all four X-squares** (9, 14, 49, 54) — the eight
highest-magnitude squares on the board, 32768 of `L_A(0)`'s 41692. The probe
`the_diagonals_carry_every_corner_and_every_x_square` asserts that containment
from `diag_index` itself, so the claim "the diagonal is the load-bearing
feature" is checked, not narrated.

**Extraction is a copy; injection is a copy.** After A converges:

```
blk = extract_diag(w_A)          // the 16 integers at diag_index(0..15)
w_B = inject_diag(zeros, blk)    // a fresh model, seeded with the block
```

Bit-determinism makes both copies **bit-identical** — `tensor_compose`'s law:
identity of weights ⇒ identity of function. That is what lifts everything
below from "measurement" to "theorem".

**Model B's task: learn the diagonal at twice the precision.** B's target is
`u[i] = 2·v[i]` on `Diag16` and `0` elsewhere — one extra fixed-point
fractional bit (`S_B = 2·S_A`), so the doubling is forced by the scale choice,
not tuned to make numbers work. This is the ordinary transfer situation: the
donor block has the right *shape* and the right *signs* and the wrong
*magnitude*, so it is a warm start, not the answer — **B still has to learn**.
Off the diagonal both runs start (and stay) at zero residual, so every
difference between the curves is on the diagonal and nowhere else.

**Three runs are raced**, identical in every way except their first 16 weights:

| run             | seeded with        | initial residual on `Diag16` |
|-----------------|--------------------|------------------------------|
| B-scratch       | zeros              | `2·v_i`                      |
| B-transferred   | A's block, `v_i`   | `v_i`                        |
| B-negated       | `−v_i` (control)   | `3·v_i`                      |

## How to prove it

Every residual is a power of two and halves exactly, so all three loss curves
are closed forms, hand-derived in `Learn.ckh` before any execution:

| pass k          | 0      | 1     | 2    | 3    | 4   | 5   | 6  | 7 | 8 |
|-----------------|--------|-------|------|------|-----|-----|----|---|---|
| `L_S` scratch   | 131152 | 32788 | 8196 | 2048 | 512 | 128 | 32 | 8 | 0 |
| `L_T` transfer  | 32788  | 8196  | 2048 | 512  | 128 | 32  | 8  | 0 | 0 |
| `L_N` negated   | 295092 | —     | —    | —    | —   | —   | —  | — | — |

The claims, each **forced by construction** and each pinned by a `test fn` in
`Probes.ck` (X1–X9) and a check in `Main.ck`'s exit-42 chain:

1. **Transfer wins at every checkpoint** — `L_T(k) < L_S(k)`, k = 0…7.
   Forced: transferred's residual is half of scratch's, everywhere, always.
2. **Transfer buys exactly one pass** — `L_S(k) = L_T(k−1)`, k = 1…8, *exact*.
   Forced: `2a >> k = a >> (k−1)` when `a` is a power of two. Not "converges
   faster" — an identity, everywhere on the curve.
3. **The quarter law, at initialisation only** — `L_S(0) = 4·L_T(0)`. From
   k = 1 the `>>` floor breaks it (`32788 ≠ 4·8196 = 32784`), and the app
   asserts the breakage too. The proof states its range of validity.
4. **One pass apart at the finish** — `L_T` reaches 0 at pass 7, `L_S` at 8.
   The shared `while<8>` bound is derived from scratch's 2⁷ residual.
5. **Bit-identity of the block** — all 16 extracted integers equal A's
   converged weights at `diag_index(k)`, and inject∘extract reads back the
   same 16. This is why claim 1 needs no error bars.
6. **The off-diagonal never moves** — all 48 non-diagonal weights of both B
   runs are 0 at every checkpoint. The experiment moved the diagonal, only.
7. **The negative control** — seeding with the *sign-flipped* block is
   **worse than seeding with nothing**: `L_N(0) = 295092 > L_S(0) = 131152`
   (`9a² > 4a²`). Without this, claims 1–4 are consistent with "any non-zero
   initialisation helps"; with it, the win is attributable to the block's
   **content**. This is the claim that makes the experiment transfer learning
   rather than initialisation folklore.

Why this counts as *proof* and not benchmark-reading: integer lanes, no
accumulation order, no float — the substrate is bit-deterministic, so the
curves are not samples from a distribution, they are **the** values, derivable
on paper (as above) and asserted in-language. In float-land, claim 2 is not
even well-formed.

## How to reproduce

From the repo root, with the bootstrap compiler built:

```sh
# 1. The app typechecks with ZERO diagnostics (no trap block — the fibonacci shape):
src/rust/target/debug/ckc check tests/corpus/ml_othello --stdlib tests/corpus/stdlib
#    → "ckc: …/tests/corpus/ml_othello is clean"

# 2. The corpus gate reconciles the app (strict-exhaustive, both ways),
#    and the capability gate reconciles the four cells this app landed:
cd src/rust && cargo test -p ck_driver --test corpus --test capability
```

**What cannot run yet, and where that is declared.** The app typechecks but
does not reach a binary today: the `take ++ [v] ++ drop` spelling is the only
list write the language has, and it is `codegen: Unsupported` even on a bare
`List<Int, 4>` — so *no* program that updates a bounded list runs, this one
included. That gap and four sibling findings are declared in this folder's
`trap.md` (prose) and pinned as capability cells
(`list_concat_bound_narrows_through_a_let_slot` and three more), so the fix
queue owns them. The moment list writes lower, `Probes.ck`'s 23 `test fn`s and
`Main.ck`'s exit-42 chain (codes 10–19 rules, 20–29 training, 30–39 transfer)
execute the whole proof mechanically — until then the curves above are checked
by hand-derivation (this file and the module headers show every step) and the
assertions stand in the source as the machine-checkable spec.

To re-derive the numbers yourself: the table's magnitude census is
`64×8 · 32×8 · 8×8 · 4×8 · 2×20 · 1×12` (64 squares); `L_A(k) = Σ (|v| >> k)²`
gives the A-curve; on `Diag16` the census is `64×8 · 2×4 · 1×4`, and scaling
the residuals by 2 (scratch), 1 (transferred) and 3 (negated) gives the three
B-curves. Every number in the tables above falls out in a few lines.
