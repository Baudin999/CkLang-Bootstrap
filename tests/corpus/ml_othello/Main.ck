// ml_othello — Othello's rules, an integer square-value LEARNER, and a
// TRANSFER-LEARNING experiment that extracts the two long diagonals out of a
// trained model, injects them into a second model at a different fixed-point
// scale, and makes that model learn diagonals faster than an identical model
// starting from nothing. Written entirely in records, `data` sums and bounded
// lists: NO `Floor`, NO `Alloc`, NO `Region`, NO float, NO `/`, NO `%`, NO
// softmax and NO exp. It is the only entry on the ML track with no carved-region
// substrate underneath it, which is the capability it exists to demonstrate —
// the integer-native learning story does not depend on the floor.
//
// THE RUN, IN ORDER:
//   1. TRAIN MODEL A from zeros on the 64 one-hot probe boards toward
//      `Othello::value_table()`, the static square-value table. 8 passes; the
//      loss curve is the closed form 41692 -> 10420 -> 2600 -> 648 -> 160 -> 40
//      -> 8 -> 0, hand-derived in `Learn.ckh` and reproduced here.
//   2. EXTRACT the 16 diagonal weights out of the converged A.
//   3. DERIVE Model B's target: `2 * v` on the diagonals, 0 elsewhere — the
//      doubling is Model B's extra fractional bit (`S_B = 2 * S_A`), forced by
//      the scale, not chosen to make the sum work.
//   4. RACE three identical learners against that target:
//        B-scratch      starts at 0                     L(0) = 131152
//        B-transferred  starts at A's extracted block    L(0) =  32788
//        B-negated      starts at the NEGATED block      L(0) = 295092
//      Transferred dominates scratch at every checkpoint, beats it by EXACTLY
//      one pass everywhere on the curve (`L_S(k) = L_T(k-1)`), and converges one
//      pass earlier. Negated — the control — is worse than starting from
//      nothing, which is what proves the win comes from the block's CONTENT and
//      not from the mere act of seeding.
//
// THE PROOF CHAIN. `tensor_train`'s `first` / `bad` / `bad_gt` fold: a
// first-failure-wins accumulator in which each check names itself. Exit 42 iff
// every check holds; 10..19 names a RULES failure, 20..29 a TRAINING failure,
// 30..39 a TRANSFER failure. It is a fold and not Dijkstra's nested-`match`
// pyramid because there are thirty checks here and a thirty-deep pyramid is
// unreadable.
//
// WHY THE CHAIN COMPARES INTS ONLY. `==` on a `List` has no impl (`E0728`) and
// `==` on a `data` sum has none either, so nothing here compares two boards or
// two models directly; every property is folded to a COUNT first
// (`block_matches`, `dominates`, `off_diag_zeros`, ...) and the count is what the
// chain checks. `Probes.ck` states the same properties through `Assert::equal`,
// which does reach a list `Equals` where the operator does not — the two ways to
// compare, one of them available (`trap.md` finding 5).
//
// WHY `Main` NEVER NAMES A `Disc` VARIANT. A `data` sum's variant does not lift
// to its union across a module boundary in list-element position, so every board
// here is built through `Othello::from_codes` out of Int square CODES (0 empty,
// 1 black, 2 white) and every player comes from `Othello::black()` /
// `white()` / `empty()`. That is `trap.md` finding 3, and the file layout is
// built so the finding costs the app nothing.

mod Main

// ── the proof-chain fold ─────────────────────────────────────────────────────

// One equality check: 0 when `got == want`, else this check's failure code.
fn bad(got: Int, want: Int, code: Int) -> Int =
  match got == want {
    true  -> 0,
    false -> code
  }

// One strict-order check: 0 when `hi > lo`, else this check's failure code.
fn bad_gt(hi: Int, lo: Int, code: Int) -> Int =
  match hi > lo {
    true  -> 0,
    false -> code
  }

// First-failure-wins fold: keep an earlier failure, else take the next result.
fn first(sofar: Int, next: Int) -> Int =
  match sofar == 0 {
    true  -> next,
    false -> sofar
  }

// The one Bool -> Int doorway. Booleans are folded to counts before the chain
// sees them, so every comparison in the chain is between two Ints.
fn b2i(x: Bool) -> Int =
  match x {
    true  -> 1,
    false -> 0
  }

// The conservation witness: empty + black + white over all 64 squares. A board
// can only ever hold 64 discs-or-gaps, so any move that loses or invents one
// shows up here.
fn census(b: Othello::Board) -> Int =
  (Othello::count_of(b, Othello::empty()) + Othello::count_of(b, Othello::black()))
    + Othello::count_of(b, Othello::white())

// ── fixtures, built out of Int codes only ────────────────────────────────────

// The four corners black, the four X-squares white — the eight |v| = 64 squares,
// all of them on a long diagonal. The evaluator prices it at
// 4 * 64 - 4 * (-64) = 512.
fn corner_board() -> Othello::Board = {
  let c1: List<Int, 64> = Othello::set_at(Othello::zeros(), 0, 1);
  let c2: List<Int, 64> = Othello::set_at(c1, 7, 1);
  let c3: List<Int, 64> = Othello::set_at(c2, 56, 1);
  let c4: List<Int, 64> = Othello::set_at(c3, 63, 1);
  let c5: List<Int, 64> = Othello::set_at(c4, 9, 2);
  let c6: List<Int, 64> = Othello::set_at(c5, 14, 2);
  let c7: List<Int, 64> = Othello::set_at(c6, 49, 2);
  let c8: List<Int, 64> = Othello::set_at(c7, 54, 2);
  Othello::from_codes(c8)
}

fn main() -> Int {
  let bl = Othello::black();
  let wh = Othello::white();
  let v = Othello::value_table();

  // ── (1) the rules, on the standard opening ────────────────────────────────
  let start = Othello::start();
  let after19 = Othello::apply_move(start, 19, bl);

  // Black's four openings are d3 = 19, c4 = 26, f5 = 37 and e6 = 44; each
  // brackets exactly one white disc.
  let openings_legal =
    (b2i(Othello::is_legal(start, 19, bl)) + b2i(Othello::is_legal(start, 26, bl)))
      + (b2i(Othello::is_legal(start, 37, bl)) + b2i(Othello::is_legal(start, 44, bl)));
  // Square 0 is empty but brackets nothing; 27 is occupied; 63 is empty and far
  // from every disc.
  let non_moves_legal =
    (b2i(Othello::is_legal(start, 0, bl)) + b2i(Othello::is_legal(start, 27, bl)))
      + b2i(Othello::is_legal(start, 63, bl));
  let opening_flips =
    (Othello::flips_at(start, 19, bl) + Othello::flips_at(start, 26, bl))
      + (Othello::flips_at(start, 37, bl) + Othello::flips_at(start, 44, bl));
  // White's three replies to d3 are c3 = 18, e3 = 20 and c4 = 34 — the three
  // squares from which a straight run of black ends on White's disc at 36.
  let replies_legal =
    (b2i(Othello::is_legal(after19, 18, wh)) + b2i(Othello::is_legal(after19, 20, wh)))
      + b2i(Othello::is_legal(after19, 34, wh));
  let forced_passes =
    b2i(Othello::must_pass(start, bl)) + b2i(Othello::must_pass(start, wh));

  // ── (2) train Model A ─────────────────────────────────────────────────────
  let zeros = Othello::zeros();
  let c_a = Learn::curve(zeros, v);
  let w_a = Learn::train(zeros, v, Learn::passes());

  // A game played out greedily by both sides under the LEARNED table — the one
  // place the model is used as a policy rather than as a regression target.
  let played = Othello::self_play(start, w_a);

  // ── (3) extract, derive B's target, seed the three runs ───────────────────
  let blk = Learn::extract_diag(w_a);
  let u = Learn::diag_target(v);
  let w0_t = Learn::inject_diag(zeros, blk);
  let w0_n = Learn::inject_diag(zeros, Learn::negate_block(blk));
  let round_trip = Learn::extract_diag(w0_t);

  // ── (4) race the three runs ───────────────────────────────────────────────
  let c_s = Learn::curve(zeros, u);
  let c_t = Learn::curve(w0_t, u);
  let c_n = Learn::curve(w0_n, u);
  let w_s = Learn::train(zeros, u, Learn::passes());
  let w_t = Learn::train(w0_t, u, Learn::passes());

  // ── the chain: 10..19 rules ───────────────────────────────────────────────
  let r0 = bad(Othello::legal_count(start, bl), 4, 10);
  let r1 = first(r0, bad(openings_legal, 4, 11));
  let r2 = first(r1, bad(non_moves_legal, 0, 12));
  let r3 = first(r2, bad(opening_flips, 4, 13));
  let r4 = first(r3, bad(Othello::count_of(after19, bl), 4, 14));
  let r5 = first(r4, bad(Othello::count_of(after19, wh), 1, 15));
  let r6 = first(r5, bad(Othello::legal_count(after19, wh), 3, 16));
  let r7 = first(r6, bad(replies_legal, 3, 17));
  let r8 = first(r7, bad(forced_passes, 0, 18));
  let r9 = first(r8, first(bad(census(start), 64, 19),
                    first(bad(census(after19), 64, 19), bad(census(played), 64, 19))));

  // ── the chain: 20..29 training ────────────────────────────────────────────
  let t0 = first(r9, bad(Othello::evaluate(corner_board(), bl, v), 512, 20));
  let t1 = first(t0, bad(c_a[0], 41692, 21));
  let t2 = first(t1, bad(c_a[1], 10420, 22));
  let t3 = first(t2, bad(c_a[3], 648, 23));
  let t4 = first(t3, bad(c_a[7], 0, 24));
  let t5 = first(t4, bad(Learn::strictly_decreasing(c_a, 7), 7, 25));
  let t6 = first(t5, bad(Learn::loss(w_a, v), 0, 26));
  let t7 = first(t6, first(bad(w_a[0], 64, 27),
                    first(bad(w_a[9], 0 - 64, 27),
                    first(bad(w_a[27], 1, 27), bad(w_a[1], 0 - 32, 27)))));
  let t8 = first(t7, first(bad(Learn::residual_after(64, 7), 0, 28),
                           bad(Learn::residual_after(0 - 64, 7), 0, 28)));
  // The contrast that justifies `half_away`: the naive arithmetic-shift step
  // STALLS on a positive residual of 1, and this app's step lands.
  let t9 = first(t8, first(bad(Learn::floor_step(1), 1, 29),
                           bad(Learn::away_step(1), 0, 29)));

  // ── the chain: 30..39 transfer ────────────────────────────────────────────
  let x0 = first(t9, bad(Learn::block_matches(blk, w_a), 16, 30));
  let x1 = first(x0, bad(Learn::blocks_match(round_trip, blk), 16, 31));
  let x2 = first(x1, first(bad(c_t[0], 32788, 32), bad(c_s[0], 131152, 32)));
  let x3 = first(x2, first(bad(Learn::off_diag_zeros(w_t), 48, 33),
                           bad(Learn::off_diag_zeros(w_s), 48, 33)));
  let x4 = first(x3, bad(c_s[0], 4 * c_t[0], 34));
  // The quarter law holds ONLY at initialisation: from k = 1 the floor in `>>`
  // breaks it, and 32788 > 4 * 8196 = 32784.
  let x5 = first(x4, bad_gt(c_s[1], 4 * c_t[1], 35));
  let x6 = first(x5, bad(Learn::dominates(c_t, c_s, 8), 8, 36));
  let x7 = first(x6, bad(Learn::shifted_equal(c_s, c_t, 8), 8, 37));
  let x8 = first(x7, first(bad(c_t[7], 0, 38),
                    first(bad(c_s[7], 8, 38), bad(c_s[8], 0, 38))));
  let x9 = first(x8, first(bad(c_n[0], 295092, 39),
                           bad_gt(c_n[0], c_s[0], 39)));

  match x9 == 0 {
    true  -> 42,
    false -> x9
  }
}
