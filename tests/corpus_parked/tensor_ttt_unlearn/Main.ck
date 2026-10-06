// tensor_ttt_unlearn — EXACT UNLEARNING of ONE human-readable tic-tac-toe game
// (capability C3, design_t4.md PART C3). THIS FILE is the full pipeline + the
// exit-42 proof chain. It REUSES the landed tensor_ttt kernels (frozen 48-unit
// conjunction layer + 9×48 margin head, the retrograde sweep, the FNV/wsum
// fingerprints — COPIED into the `Tul` module, not cross-referenced) and PROVES:
// unlearn-by-replay BIT-EQUALS fresh-without, with a genuine nonzero prefix and
// nonzero influence, all in pure CkLang over the tiny floor. NO recursion, NO `/`,
// NO `%`, NO float, NO new intrinsic, NO floor change. Prose in Tul.ckh.
//
// ─── THE REMOVED GAME (design_t4.md §C3.1 — X-first, X wins) ─────────────────────
//   moves [1,7,3,8,6,0,4,2,5]; visited X-to-move tactical states (even plies 4/6/8):
//   code 17526 (block, idx 1867), 18257 (block, idx 1944), 18356 (win, idx 1959).
//   n = 2010 → n' = 2007, r = 3, i0 = 1867.
//
// ─── THE CHECKPOINT/REPLAY LAW (§C3.2/§C3.3) ────────────────────────────────────
//   K = 1024; resume cp = W_1024 at p = ⌊i0/K⌋·K = 1024 (< i0 = 1867). ALL THREE
//   runs execute a FIXED 17 update-passes (no early stopping). ORIGINAL over 2010
//   snapshots cp; FRESH over 2007 from Wh=0; UNLEARN resumes cp at step p and
//   replays the 2007-suffix. orig hash 12898097497737624469 (the LANDED anchor);
//   fresh == unlearn hash 10470115634278858613.
//
// ─── THE EXIT CHAIN (first-failure-wins; design_t4.md §C3.6) ─────────────────────
//   42 — TUL-1..5, DV all held.
//   10 — orig (LANDED) head hash intact.        16 — TUL-3: ≥1 head word differs.
//   11 — TUL-2: prefix reuse non-tautological.   17 — TUL-4: ul_steps = 17n'−p.
//   12 — TUL-1: 0 < p < i0.                       18 — TUL-4: fs_steps = 17n'.
//   13 — TUL-1: unlearn bit-equals fresh.         19 — TUL-4: reuse = p.
//   14 — TUL-1: unlearn hash == fresh hash.       20 — TUL-5: Σ Wh_unlearn = 0.
//   15 — TUL-3: influence nonzero.
//
// ─── THE RESULTS FILE (ttt_unlearn.results, 25 words = 200 bytes) ───────────────
//   [0] n=2010 [1] r=3 [2] n'=2007 [3] epochs=17 [4] i0=1867 [5] K=1024 [6] p=1024
//   [7] cp_index=1 [8] orig_hash [9] fresh_hash [10] unlearn_hash [11] eq=1
//   [12] delta_nz=1 [13] delta_words=66 [14] delta_L1=68 [15] delta_hash
//   [16] ul_steps=33095 [17] fs_steps=34119 [18] reuse=1024 [19] prefix_ok=1
//   [20] wsum_unlearn=0 [21] fresh_loss=0 [22..24] removed codes 17526/18257/18356

mod Main

fn main() -> Int {
  let region = Alloc::os_acquire(2600000::usize);
  // ── Constant tables + per-code decode scratch + the game board. ──
  let pow3    = Alloc::slice(region, 0::usize, 72::usize);
  let lines   = Alloc::slice(region, 72::usize, 192::usize);
  let units   = Alloc::slice(region, 264::usize, 1536::usize);
  let cells   = Alloc::slice(region, 1800::usize, 72::usize);
  let gb      = Alloc::slice(region, 1872::usize, 72::usize);       // game-walk board
  let game    = Alloc::slice(region, 1944::usize, 72::usize);       // the move list
  let removed = Alloc::slice(region, 2016::usize, 72::usize);       // the 3 removed codes
  // ── Per-code retrograde tables (19683 Int lanes each). ──
  let outc    = Alloc::slice(region, 2088::usize, 157464::usize);
  let dist    = Alloc::slice(region, 159552::usize, 157464::usize);
  let best    = Alloc::slice(region, 317016::usize, 157464::usize);
  // ── The full (2010) + shortened (2007) example tables (stride 59). ──
  let ex      = Alloc::slice(region, 474480::usize, 949192::usize);
  let ex_sh   = Alloc::slice(region, 1423672::usize, 947776::usize);
  // ── Head-training scratch + the four heads + the two checkpoints + the diff. ──
  let z       = Alloc::slice(region, 2371448::usize, 72::usize);
  let dz      = Alloc::slice(region, 2371520::usize, 72::usize);
  let wh_o    = Alloc::slice(region, 2371592::usize, 3456::usize);  // original head
  let wh_f    = Alloc::slice(region, 2375048::usize, 3456::usize);  // fresh-without head
  let wh_u    = Alloc::slice(region, 2378504::usize, 3456::usize);  // unlearn head (+prefix scratch)
  let cp      = Alloc::slice(region, 2381960::usize, 3456::usize);  // W_1024 (full run)
  let cp_sh   = Alloc::slice(region, 2385416::usize, 3456::usize);  // W_1024 (shortened prefix)
  let diff    = Alloc::slice(region, 2388872::usize, 3456::usize);  // per-word influence delta
  let results = Alloc::slice(region, 2392328::usize, 200::usize);   // ttt_unlearn.results (25)

  Tul::fill_pow3(pow3);
  Tul::fill_lines(lines);
  Tul::fill_units(lines, units);
  Tul::fill_game(game);
  Tul::sweep(pow3, lines, cells, outc, dist, best);

  // ── The full 2010-state dataset + the removed game's tactical states. ──
  let nex = Tul::build_examples(pow3, lines, units, cells, best, ex);
  let r = Tul::game_codes(pow3, lines, gb, game, removed);
  let c0 = Tul::lane(removed, 0::usize);
  let c1 = Tul::lane(removed, 1::usize);
  let c2 = Tul::lane(removed, 2::usize);

  // ── The shortened 2007-state dataset (order preserved). ──
  let nprime = Tul::filter_examples(ex, nex, ex_sh, c0, c1, c2);

  // ── i0 = first removed dataset index; p = ⌊i0/K⌋·K, cp_index = ⌊i0/K⌋ (K=1024). ──
  let idx0 = Tul::find_index(ex, nex, c0);
  let idx1 = Tul::find_index(ex, nex, c1);
  let idx2 = Tul::find_index(ex, nex, c2);
  let i01 = match idx0 < idx1 { true -> idx0     false -> idx1 };
  let i0 = match i01 < idx2 { true -> i01     false -> idx2 };
  let cp_index = i0 >> 10;
  let p = cp_index * 1024;

  // ═══ ORIGINAL: 17 fixed passes over the 2010-list, snapshotting cp = W_1024. ═══
  let orig_steps = Tul::train_fixed(ex, nex, 17, 0, p, wh_o, cp, z, dz);
  let orig_hash = Tul::whash(wh_o);

  // ═══ TUL-2: the shortened list's OWN first-1024-step weight, then bit-compare. ═══
  let pre_steps = Tul::train_fixed(ex_sh, nprime, 1, 0, p, wh_u, cp_sh, z, dz);
  let prefix_diff = Tul::regions_differ(cp, cp_sh, 432);
  let prefix_ok = match prefix_diff == 0 { true -> 1     false -> 0 };

  // ═══ FRESH-WITHOUT: 17 fixed passes over the 2007-list from Wh=0. ═══
  let fs_steps = Tul::train_fixed(ex_sh, nprime, 17, 0, 0 - 1, wh_f, cp_sh, z, dz);
  let fresh_hash = Tul::whash(wh_f);
  let fresh_loss = Tul::total_loss(ex_sh, nprime, wh_f, z);

  // ═══ UNLEARN-BY-REPLAY: resume cp = W_1024 at step p, replay the 2007-suffix. ═══
  Tul::copy_head(cp, wh_u);
  let ul_steps = Tul::train_fixed(ex_sh, nprime, 17, p, 0 - 1, wh_u, cp_sh, z, dz);
  let unlearn_hash = Tul::whash(wh_u);

  // ── Bit-equality + the influence-delta artifact + the invariant witness. ──
  let eq_diff = Tul::regions_differ(wh_f, wh_u, 432);
  let eq = match eq_diff == 0 { true -> 1     false -> 0 };
  Tul::wdiff_into(wh_o, wh_u, diff, 432);
  let delta_words = Tul::count_nonzero(diff, 432);
  let delta_l1 = Tul::abs_sum(diff, 432);
  let delta_hash = Tul::fnv_region(diff, 0, 432);
  let delta_nz = match orig_hash != unlearn_hash { true -> 1     false -> 0 };
  let wsum_unlearn = Tul::wsum(wh_u);
  let reuse = p;

  // ── Emit ttt_unlearn.results (25 deterministic words). ──
  Tul::iput(results, 0, nex);
  Tul::iput(results, 1, r);
  Tul::iput(results, 2, nprime);
  Tul::iput(results, 3, 17);
  Tul::iput(results, 4, i0);
  Tul::iput(results, 5, 1024);
  Tul::iput(results, 6, p);
  Tul::iput(results, 7, cp_index);
  Tul::iput(results, 8, orig_hash);
  Tul::iput(results, 9, fresh_hash);
  Tul::iput(results, 10, unlearn_hash);
  Tul::iput(results, 11, eq);
  Tul::iput(results, 12, delta_nz);
  Tul::iput(results, 13, delta_words);
  Tul::iput(results, 14, delta_l1);
  Tul::iput(results, 15, delta_hash);
  Tul::iput(results, 16, ul_steps);
  Tul::iput(results, 17, fs_steps);
  Tul::iput(results, 18, reuse);
  Tul::iput(results, 19, prefix_ok);
  Tul::iput(results, 20, wsum_unlearn);
  Tul::iput(results, 21, fresh_loss);
  Tul::iput(results, 22, c0);
  Tul::iput(results, 23, c1);
  Tul::iput(results, 24, c2);
  let fd = Floor::openat(-100, "ttt_unlearn.results\0"::String, 577, 420);
  Floor::write_bytes(fd, results, 200);
  Floor::close(fd);

  // ── Exit-chain flags computed into locals BEFORE release (the Fed law). ──
  let plt = match p > 0 { true -> match p < i0 { true -> 1     false -> 0 }     false -> 0 };
  let dw_pos = match delta_words > 0 { true -> 1     false -> 0 };
  let ul_want = 17 * nprime - p;
  let fs_want = 17 * nprime;

  Alloc::os_release(region);

  // ── The verdict fold — first failing check names itself (10..20), else 42. ──
  // The LANDED anchor 12898097497737624469 exceeds i64::MAX; its two's-complement
  // signed form is −5548646575971927147 (the fnv result carries this bit pattern).
  let c10 = Tul::bad(orig_hash, 0 - 5548646575971927147, 10); // orig (LANDED) hash intact
  let c11 = Tul::bad(prefix_ok, 1, 11);                        // TUL-2 prefix reuse non-tautological
  let c12 = Tul::bad(plt, 1, 12);                              // TUL-1 0 < p < i0
  let c13 = Tul::bad(eq, 1, 13);                               // TUL-1 unlearn bit-equals fresh
  let c14 = Tul::bad(unlearn_hash, fresh_hash, 14);            // TUL-1 hash match
  let c15 = Tul::bad_ne(orig_hash, unlearn_hash, 15);          // TUL-3 influence nonzero
  let c16 = Tul::bad(dw_pos, 1, 16);                           // TUL-3 ≥1 head word differs
  let c17 = Tul::bad(ul_steps, ul_want, 17);                   // TUL-4 ul_steps = 17n'−p
  let c18 = Tul::bad(fs_steps, fs_want, 18);                   // TUL-4 fs_steps = 17n'
  let c19 = Tul::bad(reuse, p, 19);                            // TUL-4 reuse = p
  let c20 = Tul::bad(wsum_unlearn, 0, 20);                     // TUL-5 Σ Wh_unlearn = 0

  let v0 = c10;
  let v1 = Tul::first(v0, c11);
  let v2 = Tul::first(v1, c12);
  let v3 = Tul::first(v2, c13);
  let v4 = Tul::first(v3, c14);
  let v5 = Tul::first(v4, c15);
  let v6 = Tul::first(v5, c16);
  let v7 = Tul::first(v6, c17);
  let v8 = Tul::first(v7, c18);
  let v9 = Tul::first(v8, c19);
  let verdict = Tul::first(v9, c20);
  match verdict == 0 {
    true  -> 42
    false -> verdict
  }
}
