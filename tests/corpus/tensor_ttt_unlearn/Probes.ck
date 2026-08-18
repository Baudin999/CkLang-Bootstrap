// Probes — the CkLang-native `test fn` surface of the ttt_unlearn stone, at finer
// grain than Main's exit chain. Four parts: (1) the removed GAME walk visits
// EXACTLY the three X-to-move tactical states 17526/18257/18356; (2) each removed
// code DECODES to an X-to-move tactical board (block/block/win); (3) TUL-2 — the
// original `W_1024` bit-equals the SHORTENED list's own first-1024-step weight
// (prefix reuse is non-tautological); (4) TUL-1 + TUL-3 — the unlearn-by-replay
// head BIT-EQUALS the fresh-without head (and hash), with NONZERO influence vs the
// original. Every test PASSES.
//
// THE PER-MODULE MEMORY WALL (the tensor_ttt precedent): a `test fn` may
// `os_acquire`/`Alloc::slice` and call CROSS-MODULE `Tul::` kernels that
// load/store; what walls is a `Floor::load` emitted in THIS module, so every region
// READ routes through `Tul::lane`. NO `/`, NO `%`, NO float, NO new intrinsic.

mod Probes

// ── (1) the removed set IS the game's visited X-to-move tactical states ─────────
test fn removed_set_is_the_games_tactical_states() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let pow3  = Alloc::slice(region, 0::usize, 72::usize);
  let lines = Alloc::slice(region, 72::usize, 192::usize);
  let gb    = Alloc::slice(region, 264::usize, 72::usize);
  let game  = Alloc::slice(region, 336::usize, 72::usize);
  let out   = Alloc::slice(region, 408::usize, 72::usize);
  Tul::fill_pow3(pow3);
  Tul::fill_lines(lines);
  Tul::fill_game(game);
  let r = Tul::game_codes(pow3, lines, gb, game, out);
  Assert::equal(r, 3, "the game visits exactly 3 X-to-move tactical states");
  Assert::equal(Tul::lane(out, 0::usize), 17526, "ply4 tactical block state = code 17526");
  Assert::equal(Tul::lane(out, 1::usize), 18257, "ply6 tactical block state = code 18257");
  Assert::equal(Tul::lane(out, 2::usize), 18356, "ply8 tactical win state = code 18356");
  Alloc::os_release(region);
}

// ── (2) each removed code decodes to an X-to-move tactical board ────────────────
test fn removed_codes_decode_to_x_tactical_states() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let pow3  = Alloc::slice(region, 0::usize, 72::usize);
  let lines = Alloc::slice(region, 72::usize, 192::usize);
  let cells = Alloc::slice(region, 264::usize, 72::usize);
  Tul::fill_pow3(pow3);
  Tul::fill_lines(lines);
  // 17526 = .X.|X..|.OO — cells [0,1,0,1,0,0,0,2,2]: X to move, O threatens (block).
  Tul::decode(cells, pow3, 17526);
  Assert::equal(Tul::encode(cells, pow3), 17526, "17526 round-trips decode → encode");
  Assert::equal(Tul::to_move(cells), 1, "17526 X to move");
  Assert::equal(Tul::is_terminal(cells, lines), 0, "17526 non-terminal");
  Assert::equal(Tul::two_empty(cells, lines, 2), 1, "17526 O threatens (must-block)");
  Assert::equal(Tul::two_empty(cells, lines, 1), 0, "17526 no X immediate win");
  // 18257 = OX.|X..|XOO — the second block state.
  Tul::decode(cells, pow3, 18257);
  Assert::equal(Tul::to_move(cells), 1, "18257 X to move");
  Assert::equal(Tul::two_empty(cells, lines, 2), 1, "18257 O threatens (must-block)");
  // 18356 = OXO|XX.|XOO — X immediate win on the middle row 3-4-5.
  Tul::decode(cells, pow3, 18356);
  Assert::equal(Tul::to_move(cells), 1, "18356 X to move");
  Assert::equal(Tul::two_empty(cells, lines, 1), 1, "18356 X has an immediate win (3-4-5)");
  Alloc::os_release(region);
}

// ── (3) TUL-2 — the prefix reuse is non-tautological ───────────────────────────
// The original run's W_1024 (from the FULL 2010-list) bit-equals the shortened
// 2007-list's OWN first-1024-step weight — the removed indices are all ≥ 1867 >
// 1024, so samples 0..1023 are identical and the reused prefix is a real shared
// state, not a coincidence.
test fn w1024_prefix_reuse_is_non_tautological() effect Assert {
  let region = Alloc::os_acquire(2600000::usize);
  let pow3  = Alloc::slice(region, 0::usize, 72::usize);
  let lines = Alloc::slice(region, 72::usize, 192::usize);
  let units = Alloc::slice(region, 264::usize, 1536::usize);
  let cells = Alloc::slice(region, 1800::usize, 72::usize);
  let gb    = Alloc::slice(region, 1872::usize, 72::usize);
  let game  = Alloc::slice(region, 1944::usize, 72::usize);
  let rem   = Alloc::slice(region, 2016::usize, 72::usize);
  let outc  = Alloc::slice(region, 2088::usize, 157464::usize);
  let dist  = Alloc::slice(region, 159552::usize, 157464::usize);
  let best  = Alloc::slice(region, 317016::usize, 157464::usize);
  let ex    = Alloc::slice(region, 474480::usize, 949192::usize);
  let ex_sh = Alloc::slice(region, 1423672::usize, 947776::usize);
  let z     = Alloc::slice(region, 2371448::usize, 72::usize);
  let dz    = Alloc::slice(region, 2371520::usize, 72::usize);
  let wh_a  = Alloc::slice(region, 2371592::usize, 3456::usize);
  let wh_b  = Alloc::slice(region, 2378504::usize, 3456::usize);
  let cp    = Alloc::slice(region, 2381960::usize, 3456::usize);
  let cp_sh = Alloc::slice(region, 2385416::usize, 3456::usize);
  Tul::fill_pow3(pow3);
  Tul::fill_lines(lines);
  Tul::fill_units(lines, units);
  Tul::fill_game(game);
  Tul::sweep(pow3, lines, cells, outc, dist, best);
  let nex = Tul::build_examples(pow3, lines, units, cells, best, ex);
  let r = Tul::game_codes(pow3, lines, gb, game, rem);
  let nprime = Tul::filter_examples(ex, nex, ex_sh, Tul::lane(rem, 0::usize), Tul::lane(rem, 1::usize), Tul::lane(rem, 2::usize));
  Assert::equal(nprime, 2007, "shortened dataset is 2007 states");
  // capture W_1024 of the full list and of the shortened list, then bit-compare.
  let full_steps = Tul::train_fixed(ex, nex, 1, 0, 1024, wh_a, cp, z, dz);
  let short_steps = Tul::train_fixed(ex_sh, nprime, 1, 0, 1024, wh_b, cp_sh, z, dz);
  Assert::equal(Tul::regions_differ(cp, cp_sh, 432), 0, "original W_1024 bit-equals the shortened list's own W_1024");
  Alloc::os_release(region);
}

// ── (4) TUL-1 + TUL-3 — unlearn-by-replay ≡ fresh-without, nonzero influence ────
test fn unlearn_replay_bit_equals_fresh_without() effect Assert {
  let region = Alloc::os_acquire(2600000::usize);
  let pow3  = Alloc::slice(region, 0::usize, 72::usize);
  let lines = Alloc::slice(region, 72::usize, 192::usize);
  let units = Alloc::slice(region, 264::usize, 1536::usize);
  let cells = Alloc::slice(region, 1800::usize, 72::usize);
  let gb    = Alloc::slice(region, 1872::usize, 72::usize);
  let game  = Alloc::slice(region, 1944::usize, 72::usize);
  let rem   = Alloc::slice(region, 2016::usize, 72::usize);
  let outc  = Alloc::slice(region, 2088::usize, 157464::usize);
  let dist  = Alloc::slice(region, 159552::usize, 157464::usize);
  let best  = Alloc::slice(region, 317016::usize, 157464::usize);
  let ex    = Alloc::slice(region, 474480::usize, 949192::usize);
  let ex_sh = Alloc::slice(region, 1423672::usize, 947776::usize);
  let z     = Alloc::slice(region, 2371448::usize, 72::usize);
  let dz    = Alloc::slice(region, 2371520::usize, 72::usize);
  let wh_o  = Alloc::slice(region, 2371592::usize, 3456::usize);
  let wh_f  = Alloc::slice(region, 2375048::usize, 3456::usize);
  let wh_u  = Alloc::slice(region, 2378504::usize, 3456::usize);
  let cp    = Alloc::slice(region, 2381960::usize, 3456::usize);
  let cp_sh = Alloc::slice(region, 2385416::usize, 3456::usize);
  Tul::fill_pow3(pow3);
  Tul::fill_lines(lines);
  Tul::fill_units(lines, units);
  Tul::fill_game(game);
  Tul::sweep(pow3, lines, cells, outc, dist, best);
  let nex = Tul::build_examples(pow3, lines, units, cells, best, ex);
  let r = Tul::game_codes(pow3, lines, gb, game, rem);
  let nprime = Tul::filter_examples(ex, nex, ex_sh, Tul::lane(rem, 0::usize), Tul::lane(rem, 1::usize), Tul::lane(rem, 2::usize));
  // ORIGINAL 17 passes over 2010; FRESH 17 over 2007; UNLEARN resume cp at step 1024.
  let os = Tul::train_fixed(ex, nex, 17, 0, 1024, wh_o, cp, z, dz);
  let orig_hash = Tul::whash(wh_o);
  let fs = Tul::train_fixed(ex_sh, nprime, 17, 0, 0 - 1, wh_f, cp_sh, z, dz);
  let fresh_hash = Tul::whash(wh_f);
  Tul::copy_head(cp, wh_u);
  let us = Tul::train_fixed(ex_sh, nprime, 17, 1024, 0 - 1, wh_u, cp_sh, z, dz);
  let unlearn_hash = Tul::whash(wh_u);
  Assert::equal(Tul::regions_differ(wh_f, wh_u, 432), 0, "TUL-1: unlearn head bit-equals fresh-without head");
  Assert::equal(unlearn_hash, fresh_hash, "TUL-1: unlearn hash == fresh hash (10470115634278858613)");
  // 12898097497737624469 > i64::MAX; its signed two's-complement form is below.
  Assert::equal(orig_hash, 0 - 5548646575971927147, "original head hash is the LANDED tensor_ttt anchor");
  let nz = match orig_hash != unlearn_hash { true -> 1     false -> 0 };
  Assert::equal(nz, 1, "TUL-3: influence nonzero — original hash != unlearn hash");
  Assert::equal(us, 33095, "TUL-4: unlearn replayed 17n' − p = 33095 steps");
  Assert::equal(fs, 34119, "TUL-4: fresh-without ran 17n' = 34119 steps");
  Alloc::os_release(region);
}
