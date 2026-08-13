// Probes — the CkLang-native `test fn` surface of `ml_othello`, at finer grain
// than `Main`'s exit chain: 23 properties in four groups. The RULES (R1..R7) are
// hand-derived from the standard opening — White on 27 and 36, Black on 28 and
// 35, Black to move — square by square, not taken from the literature. The
// LEARNED EVALUATOR (E1..E3) is priced on three named positions, one of which
// says something unflattering and is kept for exactly that reason. The TRAINING
// (T1..T4) asserts the closed-form loss curve the header derives. The TRANSFER
// (X1..X9) asserts all seven claims, including the negative control.
//
// `test fn` + `Assert::equal` is how CkLang states a property
// (docs/effects.md · "Writing tests"). Two notes on what can be asserted:
//
//   * `Assert::equal(xs, ys)` on two lists is available; the `==` OPERATOR on
//     two lists is `E0728`. Two ways to compare, one of them reachable — so
//     every list property here goes through `Assert::equal` and every property
//     `Main` folds into its exit chain is folded to an Int first. That is
//     `trap.md` finding 5.
//   * Nothing here names a `Disc` variant. A `data` sum's variant does not lift
//     to its union across a module boundary in list-element position
//     (`trap.md` finding 3), so every fixture is built out of Int square CODES
//     through `Othello::set_at` and `Othello::from_codes`, and every player
//     comes from `Othello::black()` / `white()`. Codes are 0 empty, 1 black,
//     2 white.
//
// The fixtures below are FUNCTIONS, not constants: CkLang has no ambient state
// and these are pure, so a fixture is just a call. `w_a()` retrains Model A each
// time it is named — which is the honest reading, because determinism is total:
// integer lanes, no accumulation order to disturb, the same 41692 -> 0 every
// time.

mod Probes

// ── fixtures: positions ──────────────────────────────────────────────────────

// The standard opening, Black to move.
fn start() -> Othello::Board = Othello::start()

// After Black's d3 (square 19), which brackets the white disc on 27.
fn after19() -> Othello::Board = Othello::apply_move(Othello::start(), 19, Othello::black())

// The four corners black, the four X-squares white: the eight |v| = 64 squares
// of the table, every one of them on a long diagonal.
fn corners() -> Othello::Board = {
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

// Black on 18 and 36, White on 9 and 45, Black to move. Two legal moves: the
// corner 0 (bracketing the white disc on 9 against the black disc on 18) and the
// X-square 54 (bracketing 45 against 36). Built for E3.
fn skew() -> Othello::Board = {
  let c1: List<Int, 64> = Othello::set_at(Othello::zeros(), 18, 1);
  let c2: List<Int, 64> = Othello::set_at(c1, 36, 1);
  let c3: List<Int, 64> = Othello::set_at(c2, 9, 2);
  let c4: List<Int, 64> = Othello::set_at(c3, 45, 2);
  Othello::from_codes(c4)
}

// ── fixtures: models ─────────────────────────────────────────────────────────

// Model A's target: the static square-value table.
fn v() -> List<Int, 64> = Othello::value_table()

// Model A's loss curve and its converged weights, trained from zeros.
fn c_a() -> List<Int, 9> = Learn::curve(Othello::zeros(), v())
fn w_a() -> List<Int, 64> = Learn::train(Othello::zeros(), v(), Learn::passes())

// The 16-weight diagonal block extracted from the converged Model A.
fn blk() -> List<Int, 16> = Learn::extract_diag(w_a())

// Model B's target: 2 * v on the two long diagonals, 0 elsewhere — the one extra
// fractional bit of B's fixed-point scale.
fn u() -> List<Int, 64> = Learn::diag_target(v())

// The three seeds: nothing, A's block, A's block sign-flipped.
fn w0_s() -> List<Int, 64> = Othello::zeros()
fn w0_t() -> List<Int, 64> = Learn::inject_diag(Othello::zeros(), blk())
fn w0_n() -> List<Int, 64> = Learn::inject_diag(Othello::zeros(), Learn::negate_block(blk()))

// The three loss curves.
fn c_s() -> List<Int, 9> = Learn::curve(w0_s(), u())
fn c_t() -> List<Int, 9> = Learn::curve(w0_t(), u())
fn c_n() -> List<Int, 9> = Learn::curve(w0_n(), u())

// The two converged B models whose off-diagonals must never have moved.
fn w_s() -> List<Int, 64> = Learn::train(w0_s(), u(), Learn::passes())
fn w_t() -> List<Int, 64> = Learn::train(w0_t(), u(), Learn::passes())

// ── (R) the rules ────────────────────────────────────────────────────────────

// R1. The opening position gives Black exactly four moves — the four squares
// from which a straight run of white ends on a black disc.
test fn black_has_four_opening_moves() {
  Assert::equal(Othello::legal_count(start(), Othello::black()), 4,
    "the standard opening leaves Black exactly four legal squares");
}

// R2. Those four are d3 = 19, c4 = 26, f5 = 37 and e6 = 44. Square 0 is empty
// but brackets nothing, 27 is occupied, 63 is empty and far from every disc.
test fn the_four_openings_are_d3_c4_f5_e6() {
  Assert::equal(Othello::is_legal(start(), 19, Othello::black()), true, "d3 = 19 is legal");
  Assert::equal(Othello::is_legal(start(), 26, Othello::black()), true, "c4 = 26 is legal");
  Assert::equal(Othello::is_legal(start(), 37, Othello::black()), true, "f5 = 37 is legal");
  Assert::equal(Othello::is_legal(start(), 44, Othello::black()), true, "e6 = 44 is legal");
  Assert::equal(Othello::is_legal(start(), 0, Othello::black()), false,
    "square 0 is empty but brackets nothing");
  Assert::equal(Othello::is_legal(start(), 27, Othello::black()), false,
    "square 27 is occupied, so it is not a move");
  Assert::equal(Othello::is_legal(start(), 63, Othello::black()), false,
    "square 63 is empty and adjacent to no disc");
}

// R3. Each opening brackets exactly one disc: the run between the played square
// and the nearest black disc is one white disc long in every one of the four
// directions that work.
test fn each_opening_flips_exactly_one_disc() {
  Assert::equal(Othello::flips_at(start(), 19, Othello::black()), 1, "d3 flips one");
  Assert::equal(Othello::flips_at(start(), 26, Othello::black()), 1, "c4 flips one");
  Assert::equal(Othello::flips_at(start(), 37, Othello::black()), 1, "f5 flips one");
  Assert::equal(Othello::flips_at(start(), 44, Othello::black()), 1, "e6 flips one");
}

// R4. A move ADDS one disc and TURNS one: Black goes 2 -> 4 (the placed disc
// plus the flipped one), White goes 2 -> 1, and the board holds five discs.
test fn a_move_adds_one_disc_and_turns_one() {
  Assert::equal(Othello::count_of(after19(), Othello::black()), 4,
    "Black placed one on 19 and turned the white disc on 27");
  Assert::equal(Othello::count_of(after19(), Othello::white()), 1,
    "White is down to the disc on 36");
  Assert::equal(Othello::count_of(after19(), Othello::empty()), 59,
    "five squares are occupied, 59 remain empty");
}

// R5. White's replies to d3 are exactly c3 = 18, e3 = 20 and c4 = 34: White's
// only disc is on 36, and the three directions out of 36 that run over black
// discs to an empty square are NW (27 -> 18), N (28 -> 20) and W (35 -> 34).
test fn white_has_three_replies_to_d3() {
  Assert::equal(Othello::legal_count(after19(), Othello::white()), 3,
    "White has exactly three replies to d3");
  Assert::equal(Othello::is_legal(after19(), 18, Othello::white()), true, "c3 = 18 replies");
  Assert::equal(Othello::is_legal(after19(), 20, Othello::white()), true, "e3 = 20 replies");
  Assert::equal(Othello::is_legal(after19(), 34, Othello::white()), true, "c4 = 34 replies");
}

// R6. Neither side is ever forced to pass at the start — the opening is
// symmetric under a quarter turn, so both sides see the same four moves.
test fn neither_side_must_pass_at_the_start() {
  Assert::equal(Othello::must_pass(start(), Othello::black()), false, "Black has moves");
  Assert::equal(Othello::must_pass(start(), Othello::white()), false, "White has moves");
}

// R7. Conservation: a move may turn a disc over but can never create or destroy
// a square, so empty + black + white is 64 before and after.
test fn the_board_conserves_its_squares() {
  Assert::equal((Othello::count_of(start(), Othello::empty())
    + Othello::count_of(start(), Othello::black()))
    + Othello::count_of(start(), Othello::white()), 64,
    "the opening position accounts for all 64 squares");
  Assert::equal((Othello::count_of(after19(), Othello::empty())
    + Othello::count_of(after19(), Othello::black()))
    + Othello::count_of(after19(), Othello::white()), 64,
    "a move turns discs over; it does not create or destroy squares");
}

// ── (E) the learned evaluator ────────────────────────────────────────────────

// E1. The table prices a corner at 64 and an X-square at -64, so holding all
// four corners while the opponent holds all four X-squares scores
// 4 * 64 - 4 * (-64) = 512. Those eight squares carry 32768 of L_A(0)'s 41692,
// and every one of them lies on a long diagonal — which is what makes the
// diagonal the load-bearing block to transfer.
test fn the_table_prices_a_corner_at_sixty_four() {
  Assert::equal(Othello::evaluate(corners(), Othello::black(), v()), 512,
    "four corners mine and four X-squares theirs is 4*64 + 4*64");
}

// E2. After d3, the table discriminates between White's three replies with three
// exact numbers. c3 = 18 flips 27 and leaves White on 18 (worth 2), 27 (1) and
// 36 (1) against Black on 19, 28 and 35 (1 each): 4 - 3 = 1. e3 = 20 and
// c4 = 34 each leave White on three squares worth 1 against Black on three
// squares worth 1: 0. So the table prefers c3, by one unit.
test fn white_prefers_c3_after_d3() {
  Assert::equal(Othello::evaluate(
    Othello::apply_move(after19(), 18, Othello::white()), Othello::white(), v()), 1,
    "c3 takes the square worth 2 and scores +1");
  Assert::equal(Othello::evaluate(
    Othello::apply_move(after19(), 20, Othello::white()), Othello::white(), v()), 0,
    "e3 trades three ones for three ones");
  Assert::equal(Othello::evaluate(
    Othello::apply_move(after19(), 34, Othello::white()), Othello::white(), v()), 0,
    "c4 trades three ones for three ones");
}

// E3. The finding, kept because the corpus bar is honesty rather than flattery.
// On `skew()` Black may take the CORNER 0 or the X-SQUARE 54, and the one-ply
// static table prefers the X-square 5 to 1 — because taking the corner also
// flips the white disc on 9, and 9 is an X-square worth -64, so the corner's +64
// is cancelled by the liability that comes with it (64 - 64 + 2 + 1 - 2 = 1),
// while 54's own -64 is offset by no longer facing the opponent's -64 on 9
// (2 + 1 + 2 - 64 + 64 = 5). A static square table with a one-ply lookahead is
// NOT a strong Othello player; it is a well-defined regression target, which is
// all this app asks of it.
test fn a_one_ply_static_table_is_not_a_strong_player() {
  Assert::equal(Othello::is_legal(skew(), 0, Othello::black()), true,
    "the corner 0 is legal: 9 is bracketed against 18");
  Assert::equal(Othello::is_legal(skew(), 54, Othello::black()), true,
    "the X-square 54 is legal: 45 is bracketed against 36");
  Assert::equal(Othello::evaluate(
    Othello::apply_move(skew(), 54, Othello::black()), Othello::black(), v()), 5,
    "the X-square scores 5");
  Assert::equal(Othello::evaluate(
    Othello::apply_move(skew(), 0, Othello::black()), Othello::black(), v()), 1,
    "the corner scores only 1 — it drags the adjacent X-square in with it");
  Assert::equal(Othello::best_move(skew(), Othello::black(), v()), 54,
    "so the greedy one-ply policy plays the X-square over the corner");
}

// ── (T) the training ─────────────────────────────────────────────────────────

// T1. The halving ladder lands on BOTH signs. `>>` on a signed Int floors toward
// -inf, so `tensor_train`'s step `e - (e >> 1)` lands on a negative residual and
// STALLS FOREVER at +1 on a positive one. `half_away` rounds away from zero
// instead, so `|e|` walks 2^m -> ... -> 1 -> 0 in exactly m + 1 passes whatever
// the sign.
test fn the_halving_ladder_lands_on_both_signs() {
  Assert::equal(Learn::residual_after(64, 1), 32, "+64 halves to +32");
  Assert::equal(Learn::residual_after(64, 4), 4, "+64 is +4 after four passes");
  Assert::equal(Learn::residual_after(64, 6), 1, "+64 is +1 after six passes");
  Assert::equal(Learn::residual_after(64, 7), 0, "+64 lands on zero at pass seven");
  Assert::equal(Learn::residual_after(0 - 64, 1), 0 - 32, "-64 halves to -32");
  Assert::equal(Learn::residual_after(0 - 64, 6), 0 - 1, "-64 is -1 after six passes");
  Assert::equal(Learn::residual_after(0 - 64, 7), 0, "-64 lands on zero at pass seven");
  Assert::equal(Learn::floor_step(1), 1,
    "the arithmetic-shift step STALLS at a positive residual of 1");
  Assert::equal(Learn::floor_step(0 - 1), 0,
    "and lands at a negative one — which is why tensor_train never saw the stall");
  Assert::equal(Learn::away_step(1), 0, "the sign-symmetric step lands at +1 too");
}

// T2. Model A's loss curve is the closed form `L_A(k) = SUM_i (|v_i| >> k)^2`
// over the magnitude census 64 x8 . 32 x8 . 8 x8 . 4 x8 . 2 x20 . 1 x12, derived
// by hand before any compiler ran.
test fn model_a_loss_is_the_closed_form() {
  Assert::equal(c_a()[0], 41692, "L_A(0) = 8*64^2 + 8*32^2 + 8*8^2 + 8*4^2 + 20*4 + 12");
  Assert::equal(c_a()[1], 10420, "L_A(1) = 8*32^2 + 8*16^2 + 8*4^2 + 8*2^2 + 20*1");
  Assert::equal(c_a()[3], 648, "L_A(3) = 8*8^2 + 8*4^2 + 8*1");
  Assert::equal(c_a()[7], 0, "L_A(7) = 0: the largest magnitude is 64 = 2^6");
}

// T3. Strictly decreasing at every one of the seven adjacent pairs up to
// convergence — measured, not assumed.
test fn model_a_loss_decreases_strictly() {
  Assert::equal(Learn::strictly_decreasing(c_a(), 7), 7,
    "all seven adjacent checkpoints strictly decrease");
}

// T4. Convergence is EXACT, not approximate: the learner recovers the table
// integer for integer, on the corner, on the X-square, on the interior and on
// the edge.
test fn model_a_recovers_the_table_exactly() {
  Assert::equal(w_a()[0], 64, "the corner is recovered exactly");
  Assert::equal(w_a()[9], 0 - 64, "the X-square is recovered exactly, sign and all");
  Assert::equal(w_a()[27], 1, "the interior is recovered exactly");
  Assert::equal(w_a()[1], 0 - 32, "the C-square is recovered exactly");
  Assert::equal(Learn::loss(w_a(), v()), 0, "and the total residual is zero");
}

// ── (X) the transfer ─────────────────────────────────────────────────────────

// X1. Why the diagonal is the block worth transferring: it carries EVERY corner
// and EVERY X-square — the eight |v| = 64 squares — and its 16 indices are
// distinct, because the two long diagonals of an EVEN board never meet.
test fn the_diagonals_carry_every_corner_and_every_x_square() {
  Assert::equal(Othello::in_diag(0), true, "corner 0 is on the main diagonal");
  Assert::equal(Othello::in_diag(7), true, "corner 7 is on the anti-diagonal");
  Assert::equal(Othello::in_diag(56), true, "corner 56 is on the anti-diagonal");
  Assert::equal(Othello::in_diag(63), true, "corner 63 is on the main diagonal");
  Assert::equal(Othello::in_diag(9), true, "X-square 9 is on the main diagonal");
  Assert::equal(Othello::in_diag(14), true, "X-square 14 is on the anti-diagonal");
  Assert::equal(Othello::in_diag(49), true, "X-square 49 is on the anti-diagonal");
  Assert::equal(Othello::in_diag(54), true, "X-square 54 is on the main diagonal");
  Assert::equal(Othello::in_diag(1), false, "the C-square 1 is on neither");
  Assert::equal(Othello::diag_collisions(), 0,
    "the 16 indices are distinct: an even board has no shared centre square");
}

// X2. Extraction is a COPY: all 16 integers of the block equal Model A's
// converged weights at `diag_index(k)`. Bit-identity of weights implies identity
// of function — `tensor_compose`'s law — which is what makes the dominance claim
// a theorem about A's convergence rather than a measurement of B's run.
test fn the_extracted_block_is_bit_identical() {
  Assert::equal(Learn::block_matches(blk(), w_a()), 16,
    "all sixteen extracted integers match the model they came from");
  Assert::equal(Learn::block_matches(blk(), v()), 16,
    "and, because A converged, they match the true table as well");
}

// X3. Injection is a copy too: what goes in comes back out, integer for integer.
// Stated with `Assert::equal` on the two blocks directly, because the `==`
// operator on a list has no impl.
test fn injection_is_bit_identical() {
  Assert::equal(Learn::extract_diag(Learn::inject_diag(Othello::zeros(), blk())), blk(),
    "extract . inject is the identity on a block");
}

// X4. Claim 1 — strict dominance at every checkpoint. Forced: transferred's
// residual is |v| and scratch's is 2|v|, and `(a >> k)^2 < (2a >> k)^2` wherever
// `2a >> k` is non-zero; at k = 7 it is 0 < 8.
test fn transfer_wins_at_every_checkpoint() {
  Assert::equal(Learn::dominates(c_t(), c_s(), 8), 8,
    "the transferred curve is strictly below the scratch curve at all eight checkpoints");
}

// X5. Claim 2 — the exact one-pass identity `L_S(k) = L_T(k-1)`, k = 1..8.
// Forced: `2a >> k = a >> (k-1)` exactly for k >= 1 when `a` is a power of two,
// which every residual here is. Transfer buys EXACTLY one training pass,
// everywhere on the curve — the identity, not the vibe.
test fn transfer_buys_exactly_one_pass() {
  Assert::equal(Learn::shifted_equal(c_s(), c_t(), 8), 8,
    "scratch at pass k is transferred at pass k-1, at all eight offsets");
}

// X6. Claim 3 — the quarter law, and the exact range over which it is true.
// Doubling every residual quadruples every square while nothing has been shifted
// yet, so it holds at k = 0; from k = 1 the floor in `>>` breaks it, and
// L_S(1) = 32788 while 4 * L_T(1) = 32784. The app states the range rather than
// the pleasing generalisation.
test fn the_quarter_law_holds_only_at_initialisation() {
  Assert::equal(c_s()[0], 4 * c_t()[0], "L_S(0) = 4 * L_T(0) = 131152");
  Assert::equal(c_s()[1] == (4 * c_t()[1]), false,
    "but not at k = 1: 32788 is not 4 * 8196 = 32784");
  Assert::equal(c_s()[1] > (4 * c_t()[1]), true, "the floor in >> costs the scratch run");
}

// X7. Claim 4 — convergence one pass apart. Transferred reaches 0 at pass 7 and
// scratch at pass 8; the `passes() = 8` bound is derived from scratch's 2^7 and
// is met exactly, with no ninth pass anywhere.
test fn both_models_converge_one_pass_apart() {
  Assert::equal(c_t()[7], 0, "transferred has converged by pass 7");
  Assert::equal(c_s()[7], 8, "scratch still carries 8*1^2 at pass 7");
  Assert::equal(c_s()[8], 0, "and converges at pass 8");
}

// X8. Claim 6 — the experiment moved the diagonal and ONLY the diagonal. Off the
// block both target and seed are 0, so all 48 non-diagonal coordinates sit at
// zero residual for every run at every pass, and no update can ever move them.
test fn off_diagonal_weights_never_move() {
  Assert::equal(Learn::off_diag_zeros(w0_s()), 48, "scratch starts with 48 off-diagonal zeros");
  Assert::equal(Learn::off_diag_zeros(w0_t()), 48, "so does the transferred seed");
  Assert::equal(Learn::off_diag_zeros(w_s()), 48, "and scratch still does after eight passes");
  Assert::equal(Learn::off_diag_zeros(w_t()), 48, "and so does the transferred run");
}

// X9. Claim 7 — the negative control, and the reason claim 1 means anything.
// Seeding B with the SIGN-FLIPPED block makes the residual 3|v| instead of
// 2|v|, and `9a^2 > 4a^2`: 295092 against 131152. Transfer is not a free lunch,
// and the win comes from the block's CONTENT rather than from the act of
// seeding — without this, claim 1 is equally consistent with "any non-zero
// initialisation helps".
test fn the_wrong_block_is_worse_than_no_block() {
  Assert::equal(c_n()[0], 295092, "the negated seed starts at 8*192^2 + 4*6^2 + 4*3^2");
  Assert::equal(c_n()[0] > c_s()[0], true,
    "which is worse than starting from nothing at all");
  Assert::equal(c_n()[0] > c_t()[0], true, "and far worse than the honest transfer");
}
