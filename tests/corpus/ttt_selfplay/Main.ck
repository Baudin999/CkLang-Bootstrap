// ttt_selfplay — the 100%-SELF-PLAY tic-tac-toe stone (ml-challenges track). An
// agent learns game-theoretically OPTIMAL play from its own games via DETERMINISTIC
// INTEGER TABULAR NEGAMAX Q-LEARNING (alpha = 1, gamma = 1) — NO oracle in the
// learning loop. The retrograde solver is the evaluation JUDGE ONLY: it grades the
// learned policy and drives the perfect audit opponent, and NEVER feeds a Q-update
// (the oracle firewall). The explorer is EXPLORING STARTS — a deterministic
// systematic schedule (no RNG): every reachable (state, move) pair roots one
// self-play game each sweep, ascending (code, cell), greedy continuation, backward
// negamax update. 5 sweeps = 80835 games. Pure CkLang over the tiny floor; NO
// recursion, NO `/`, NO `%`, NO float, NO new intrinsic, NO floor change. Kernel/
// interface prose in Ttt.ckh; the native `test fn` surface in Probes.ck.
//
// ─── THE CLAIMS (design.md §8; first-failure-wins fold) ──────────────────────────
//   SP-1 convergence: greedy is outcome-optimal on all 4520 reachable states.
//   SP-2 never loses:  draws vs perfect from empty (X/O), 0 avoidable losses.
//   SP-3 beats random: 0 losses over 20000 alternating-side games (18043/1957/0).
//   SP-4 determinism:  two training runs byte-identical; reachable hash fixed.
//   SP-5 closed cost:  221047 updates == plies; sweep curve 4015,4427,4506,4520,4520.
//   SP-6 value law:    every Q entry in {-1, 0, +1}.
//
// ─── THE EXIT CHAIN ──────────────────────────────────────────────────────────────
//   42 — SP-1..6 all held.
//   10 — SP-1: outcome-optimal != 4520.        13 — SP-4: runs diverged / hash off.
//   11 — SP-2: a non-draw vs perfect, or an     14 — SP-5: updates or a curve word off.
//        avoidable loss.                        15 — SP-6: a Q entry not in {-1,0,1}.
//   12 — SP-3: a loss vs random.
//
// ─── THE RESULTS FILE (selfplay.results, 17 deterministic words = 136 bytes) ─────
//   [0] budget=80835 [1] states=4520 [2] optimal=4520 [3] updates=221047
//   [4] plies=221047 [5] cov_nonzero=12994 [6] domain=16167 [7] vsX=0 [8] vsO=0
//   [9] realized==optimal=4520 [10] avoidable=0 [11] forced=632 [12] rwins=18043
//   [13] rdraws=1957 [14] rlosses=0 [15] hash_reachable [16] hash_full

mod Main

fn main() -> Int {
  let region = Alloc::os_acquire(3400000::usize);
  // ── Constant tables + per-code scratch. ──
  let pow3    = Alloc::slice(region, 0::usize, 72::usize);
  let lines   = Alloc::slice(region, 72::usize, 192::usize);
  let cells   = Alloc::slice(region, 264::usize, 72::usize);       // root/eval decode scratch
  let gcells  = Alloc::slice(region, 336::usize, 72::usize);       // game-board scratch
  let gcells2 = Alloc::slice(region, 408::usize, 72::usize);       // audit game-board scratch
  let ncells  = Alloc::slice(region, 480::usize, 72::usize);       // negamax decode scratch
  let traj    = Alloc::slice(region, 552::usize, 288::usize);      // 9 plies x 4 lanes
  let curve   = Alloc::slice(region, 840::usize, 64::usize);       // per-sweep optimal curve
  let apres   = Alloc::slice(region, 904::usize, 24::usize);       // vs-perfect audit results
  let rres    = Alloc::slice(region, 928::usize, 24::usize);       // vs-random audit results
  let results = Alloc::slice(region, 952::usize, 136::usize);      // selfplay.results (17)
  // ── Per-code JUDGE tables (19683 Int lanes each). ──
  let outc    = Alloc::slice(region, 1088::usize, 157464::usize);
  let dist    = Alloc::slice(region, 158552::usize, 157464::usize);
  let best    = Alloc::slice(region, 316016::usize, 157464::usize);
  // ── The two Q-tables (177147 words each): run 1 + the determinism witness run 2. ──
  let q       = Alloc::slice(region, 473480::usize, 1417176::usize);
  let q2      = Alloc::slice(region, 1890656::usize, 1417176::usize);

  Ttt::fill_pow3(pow3);
  Ttt::fill_lines(lines);
  Ttt::sweep(pow3, lines, cells, outc, dist, best);   // the JUDGE (evaluation only)

  let states = Ttt::reachable_states(pow3, lines, cells);
  let domain = Ttt::pair_domain(pow3, lines, cells);
  let budget = domain * 5;

  // ── Train run 1: 5 exploring-starts sweeps; grade against the JUDGE each sweep. ──
  let mut totplies: Int = 0;
  let mut sw: Int = 0;
  while<5> sw < 5 {
    let n = Ttt::train_sweep(q, pow3, lines, cells, gcells, ncells, traj);
    totplies with mut totplies + n;
    let ok = Ttt::outcome_optimal_count(q, pow3, lines, cells, outc);
    Ttt::iput(curve, sw, ok);
    sw with mut sw + 1;
  }
  let optimal = Ttt::iget(curve, 4);
  let seen    = Ttt::coverage_seen(q, pow3, lines, cells);
  let hrows   = Ttt::fnv_reachable(q, pow3, lines, cells);
  let hfull   = Ttt::fnv_region(q, 0, 177147);
  let vlaw    = Ttt::value_law_violations(q, 177147);

  // ── Audits. ──
  let rx = Ttt::play_perfect(q, best, pow3, lines, gcells, 0, 1, 1);   // agent=X vs perfect O
  let ro = Ttt::play_perfect(q, best, pow3, lines, gcells, 0, 0, 1);   // perfect X vs agent=O
  Ttt::audit_vs_perfect_allstates(q, best, pow3, lines, cells, gcells2, outc, apres);
  Ttt::audit_vs_random(q, pow3, lines, gcells, rres);

  // ── Train run 2 (fresh q2): the byte-identity witness. ──
  let mut sw2: Int = 0;
  while<5> sw2 < 5 {
    Ttt::train_sweep(q2, pow3, lines, cells, gcells, ncells, traj);
    sw2 with mut sw2 + 1;
  }
  let qdiff  = Ttt::regions_differ(q, q2, 177147);
  let hrows2 = Ttt::fnv_reachable(q2, pow3, lines, cells);

  // ── Emit selfplay.results (17 deterministic words). ──
  let ap0 = Ttt::iget(apres, 0);
  let ap1 = Ttt::iget(apres, 1);
  let ap2 = Ttt::iget(apres, 2);
  let rr0 = Ttt::iget(rres, 0);
  let rr1 = Ttt::iget(rres, 1);
  let rr2 = Ttt::iget(rres, 2);
  Ttt::iput(results, 0, budget);
  Ttt::iput(results, 1, states);
  Ttt::iput(results, 2, optimal);
  Ttt::iput(results, 3, totplies);
  Ttt::iput(results, 4, totplies);
  Ttt::iput(results, 5, seen);
  Ttt::iput(results, 6, domain);
  Ttt::iput(results, 7, rx);
  Ttt::iput(results, 8, ro);
  Ttt::iput(results, 9, ap0);
  Ttt::iput(results, 10, ap1);
  Ttt::iput(results, 11, ap2);
  Ttt::iput(results, 12, rr0);
  Ttt::iput(results, 13, rr1);
  Ttt::iput(results, 14, rr2);
  Ttt::iput(results, 15, hrows);
  Ttt::iput(results, 16, hfull);
  let fd = Floor::openat(-100, "selfplay.results\0"::String, 577, 420);
  Floor::write_bytes(fd, results, 136);
  Floor::close(fd);

  // ── Witnesses into locals (already all locals). Curve words read before release. ──
  let cv0 = Ttt::iget(curve, 0);
  let cv1 = Ttt::iget(curve, 1);
  let cv2 = Ttt::iget(curve, 2);
  let cv3 = Ttt::iget(curve, 3);
  let cv4 = Ttt::iget(curve, 4);

  Alloc::os_release(region);

  // ── SP-1: greedy outcome-optimal on all reachable states. ──
  let c10 = Ttt::bad(optimal, 4520, 10);
  // ── SP-2: draws vs perfect (X and O from empty), 0 avoidable losses. ──
  let c11 = Ttt::first(Ttt::bad(rx, 0, 11),
            Ttt::first(Ttt::bad(ro, 0, 11),
                       Ttt::bad(ap1, 0, 11)));
  // ── SP-3: never loses vs random. ──
  let c12 = Ttt::bad(rr2, 0, 12);
  // ── SP-4: two runs byte-identical; reachable + full hashes fixed. ──
  let c13 = Ttt::first(Ttt::bad(qdiff, 0, 13),
            Ttt::first(Ttt::bad(hrows2, hrows, 13),
            Ttt::first(Ttt::bad(hrows, 4059275760441932967, 13),
                       Ttt::bad(hfull, 0 - 705116655840677935, 13))));
  // ── SP-5: closed cost + the sweep curve. ──
  let c14 = Ttt::first(Ttt::bad(totplies, 221047, 14),
            Ttt::first(Ttt::bad(cv0, 4015, 14),
            Ttt::first(Ttt::bad(cv1, 4427, 14),
            Ttt::first(Ttt::bad(cv2, 4506, 14),
            Ttt::first(Ttt::bad(cv3, 4520, 14),
                       Ttt::bad(cv4, 4520, 14))))));
  // ── SP-6: the value law. ──
  let c15 = Ttt::bad(vlaw, 0, 15);

  // The verdict fold — first failing check names itself (10..15), else 42.
  let v0 = c10;
  let v1 = Ttt::first(v0, c11);
  let v2 = Ttt::first(v1, c12);
  let v3 = Ttt::first(v2, c13);
  let v4 = Ttt::first(v3, c14);
  let verdict = Ttt::first(v4, c15);
  match verdict == 0 {
    true  -> 42
    false -> verdict
  }
}
