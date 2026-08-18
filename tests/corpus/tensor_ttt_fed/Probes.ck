// Probes — the CkLang-native `test fn` surface of the ttt_fed stone, at finer grain
// than Main's exit chain. Three parts: (1) TFD-1/TFD-2 — the four shard finals hash
// to their anchors, the two honest submissions replay-EQUAL (verdicts PASS), and
// BOTH Byzantine submissions (wrong-weights / steps-lie) replay-DIFFER (verdicts
// FAIL) → [1,1,0,0]; (2) TFD-3 — the DAMNING cross-check: the native invariant
// filter (per-column sum 0) accepts ALL FOUR submissions (pass-sum 4) and both
// Byzantine lie inside the honest range [−6,10], while REPLAY accepts only the two
// honest (verdict-sum 2) — statistics keeps exactly what verification rejects; (3)
// TFD-4 — the verified merge (Wh0+Wh1)>>1 DIFFERS from the naive (Σ four)>>2, in
// both weights and argmax policy. Every test PASSES.
//
// THE PER-MODULE MEMORY WALL (the tensor_ttt precedent): a `test fn` may
// `os_acquire`/`Alloc::slice` and call CROSS-MODULE `Fed::` kernels that
// load/store; what walls is a `Floor::load` emitted in THIS module, so every region
// READ routes through `Fed::lane`. NO `/`, NO `%`, NO float, NO new intrinsic.

mod Probes

// ── (1) TFD-1 + TFD-2 — honest shards replay-equal, both Byzantine caught ────────
test fn shard_replay_verdicts_are_one_one_zero_zero() effect Assert {
  let region = Alloc::os_acquire(1600000::usize);
  let pow3   = Alloc::slice(region, 0::usize, 72::usize);
  let lines  = Alloc::slice(region, 72::usize, 192::usize);
  let units  = Alloc::slice(region, 264::usize, 1536::usize);
  let cells  = Alloc::slice(region, 1800::usize, 72::usize);
  let outc   = Alloc::slice(region, 2088::usize, 157464::usize);
  let dist   = Alloc::slice(region, 159552::usize, 157464::usize);
  let best   = Alloc::slice(region, 317016::usize, 157464::usize);
  let ex     = Alloc::slice(region, 474480::usize, 949192::usize);
  let z      = Alloc::slice(region, 1423672::usize, 72::usize);
  let dz     = Alloc::slice(region, 1423744::usize, 72::usize);
  let final0 = Alloc::slice(region, 1423816::usize, 3456::usize);
  let final1 = Alloc::slice(region, 1427272::usize, 3456::usize);
  let final2 = Alloc::slice(region, 1430728::usize, 3456::usize);
  let final3 = Alloc::slice(region, 1434184::usize, 3456::usize);
  let sub2   = Alloc::slice(region, 1437640::usize, 3456::usize);
  let sub3   = Alloc::slice(region, 1441096::usize, 3456::usize);
  let rep    = Alloc::slice(region, 1444552::usize, 3456::usize);
  Fed::fill_pow3(pow3);
  Fed::fill_lines(lines);
  Fed::fill_units(lines, units);
  Fed::sweep(pow3, lines, cells, outc, dist, best);
  let nex = Fed::build_examples(pow3, lines, units, cells, best, ex);
  Assert::equal(nex, 2010, "the shared dataset is 2010 tactical states");
  // Honest finals; shard3 captures its 1-epoch snapshot into sub3 (the steps-lie sub).
  let a0 = Fed::train_range(ex, 0, 503, 17, 0 - 1, final0, sub3, z, dz);
  let a1 = Fed::train_range(ex, 503, 1005, 17, 0 - 1, final1, sub3, z, dz);
  let a2 = Fed::train_range(ex, 1005, 1508, 17, 0 - 1, final2, sub3, z, dz);
  let a3 = Fed::train_range(ex, 1508, 2010, 17, 1, final3, sub3, z, dz);
  // The four true/replay anchors (design_t4.md §C5.1). > i64::MAX → signed form.
  Assert::equal(Fed::whash(final0), 2163253686300414747, "shard0 final hash anchor");
  Assert::equal(Fed::whash(final1), 0 - 4117610408365222241, "shard1 final hash anchor (14329133665344329375)");
  Assert::equal(Fed::whash(final2), 200948221688918917, "shard2 true final hash anchor");
  Assert::equal(Fed::whash(final3), 0 - 3967236293169801261, "shard3 true final hash anchor (14479507780539750355)");
  // shard2 WRONG-WEIGHTS submission (perturb the first firing column k*=0).
  let kstar = Fed::make_wrong_weights(final2, sub2);
  Assert::equal(kstar, 0, "the perturbed column is the first firing unit k*=0");
  Assert::equal(Fed::whash(sub2), 2318272963322247071, "shard2 wrong-weights submission hash");
  Assert::equal(Fed::whash(sub3), 0 - 4127152143536397219, "shard3 steps-lie submission hash (14319591930173154397)");
  // Replay each declared (range, 17, lr) from Wh=0; bit-compare.
  Fed::zero_head(rep);
  let r0 = Fed::train_range(ex, 0, 503, 17, 0 - 1, rep, sub3, z, dz);
  Assert::equal(Fed::verdict_of(final0, rep), 1, "TFD-1: shard0 honest submission replay-EQUALS (verdict PASS)");
  Fed::zero_head(rep);
  let r1 = Fed::train_range(ex, 503, 1005, 17, 0 - 1, rep, sub3, z, dz);
  Assert::equal(Fed::verdict_of(final1, rep), 1, "TFD-1: shard1 honest submission replay-EQUALS (verdict PASS)");
  Fed::zero_head(rep);
  let r2 = Fed::train_range(ex, 1005, 1508, 17, 0 - 1, rep, sub3, z, dz);
  Assert::equal(Fed::regions_differ(sub2, rep, 432), 1, "shard2 wrong-weights submission DIFFERS from its replay");
  Assert::equal(Fed::verdict_of(sub2, rep), 0, "TFD-2: shard2 verdict FAIL (wrong weights)");
  Fed::zero_head(rep);
  let r3 = Fed::train_range(ex, 1508, 2010, 17, 0 - 1, rep, sub3, z, dz);
  Assert::equal(Fed::regions_differ(sub3, rep, 432), 1, "shard3 steps-lie submission DIFFERS from its replay");
  Assert::equal(Fed::verdict_of(sub3, rep), 0, "TFD-2: shard3 verdict FAIL (steps lie)");
  Alloc::os_release(region);
}

// ── (2) TFD-3 — statistics ACCEPTS all four; only replay refuses (the punchline) ─
test fn statistics_accepts_what_replay_rejects() effect Assert {
  let region = Alloc::os_acquire(1600000::usize);
  let pow3   = Alloc::slice(region, 0::usize, 72::usize);
  let lines  = Alloc::slice(region, 72::usize, 192::usize);
  let units  = Alloc::slice(region, 264::usize, 1536::usize);
  let cells  = Alloc::slice(region, 1800::usize, 72::usize);
  let outc   = Alloc::slice(region, 2088::usize, 157464::usize);
  let dist   = Alloc::slice(region, 159552::usize, 157464::usize);
  let best   = Alloc::slice(region, 317016::usize, 157464::usize);
  let ex     = Alloc::slice(region, 474480::usize, 949192::usize);
  let z      = Alloc::slice(region, 1423672::usize, 72::usize);
  let dz     = Alloc::slice(region, 1423744::usize, 72::usize);
  let final0 = Alloc::slice(region, 1423816::usize, 3456::usize);
  let final1 = Alloc::slice(region, 1427272::usize, 3456::usize);
  let final2 = Alloc::slice(region, 1430728::usize, 3456::usize);
  let final3 = Alloc::slice(region, 1434184::usize, 3456::usize);
  let sub2   = Alloc::slice(region, 1437640::usize, 3456::usize);
  let sub3   = Alloc::slice(region, 1441096::usize, 3456::usize);
  let rep    = Alloc::slice(region, 1444552::usize, 3456::usize);
  Fed::fill_pow3(pow3);
  Fed::fill_lines(lines);
  Fed::fill_units(lines, units);
  Fed::sweep(pow3, lines, cells, outc, dist, best);
  let nex = Fed::build_examples(pow3, lines, units, cells, best, ex);
  let a0 = Fed::train_range(ex, 0, 503, 17, 0 - 1, final0, sub3, z, dz);
  let a1 = Fed::train_range(ex, 503, 1005, 17, 0 - 1, final1, sub3, z, dz);
  let a2 = Fed::train_range(ex, 1005, 1508, 17, 0 - 1, final2, sub3, z, dz);
  let a3 = Fed::train_range(ex, 1508, 2010, 17, 1, final3, sub3, z, dz);
  let kstar = Fed::make_wrong_weights(final2, sub2);

  // The native invariant filter (per-column sum 0) ACCEPTS all four submissions.
  Assert::equal(Fed::colsum_zero(final0), 1, "shard0 submission preserves the per-column-sum-zero invariant");
  Assert::equal(Fed::colsum_zero(final1), 1, "shard1 submission preserves the invariant");
  Assert::equal(Fed::colsum_zero(sub2), 1, "shard2 WRONG-WEIGHTS submission STILL preserves the invariant");
  Assert::equal(Fed::colsum_zero(sub3), 1, "shard3 STEPS-LIE submission STILL preserves the invariant");
  let inv_pass_sum = ((Fed::colsum_zero(final0) + Fed::colsum_zero(final1))
                    + Fed::colsum_zero(sub2)) + Fed::colsum_zero(sub3);
  Assert::equal(inv_pass_sum, 4, "TFD-3: the invariant filter accepts ALL FOUR (statistics is fooled)");

  // Both Byzantine submissions lie inside the honest element range [−6, 10].
  let mn0 = Fed::wmin(final0);   let mn1 = Fed::wmin(final1);
  let mn2 = Fed::wmin(final2);   let mn3 = Fed::wmin(final3);
  let gmin01 = match mn0 < mn1 { true -> mn0     false -> mn1 };
  let gmin23 = match mn2 < mn3 { true -> mn2     false -> mn3 };
  let gmin = match gmin01 < gmin23 { true -> gmin01     false -> gmin23 };
  let mx0 = Fed::wmax(final0);   let mx1 = Fed::wmax(final1);
  let mx2 = Fed::wmax(final2);   let mx3 = Fed::wmax(final3);
  let gmax01 = match mx0 > mx1 { true -> mx0     false -> mx1 };
  let gmax23 = match mx2 > mx3 { true -> mx2     false -> mx3 };
  let gmax = match gmax01 > gmax23 { true -> gmax01     false -> gmax23 };
  Assert::equal(gmin, 0 - 6, "the honest element range floor is −6");
  Assert::equal(gmax, 10, "the honest element range ceiling is 10");
  Assert::equal(Fed::in_range(sub2, gmin, gmax), 1, "the wrong-weights submission lies inside [−6,10]");
  Assert::equal(Fed::in_range(sub3, gmin, gmax), 1, "the steps-lie submission lies inside [−6,10]");

  // But REPLAY accepts only the two honest shards → verdict-sum 2.
  Fed::zero_head(rep);
  let r0 = Fed::train_range(ex, 0, 503, 17, 0 - 1, rep, sub3, z, dz);
  let v0 = Fed::verdict_of(final0, rep);
  Fed::zero_head(rep);
  let r1 = Fed::train_range(ex, 503, 1005, 17, 0 - 1, rep, sub3, z, dz);
  let v1 = Fed::verdict_of(final1, rep);
  Fed::zero_head(rep);
  let r2 = Fed::train_range(ex, 1005, 1508, 17, 0 - 1, rep, sub3, z, dz);
  let v2 = Fed::verdict_of(sub2, rep);
  Fed::zero_head(rep);
  let r3 = Fed::train_range(ex, 1508, 2010, 17, 0 - 1, rep, sub3, z, dz);
  let v3 = Fed::verdict_of(sub3, rep);
  let verdict_sum = ((v0 + v1) + v2) + v3;
  Assert::equal(verdict_sum, 2, "TFD-3: REPLAY accepts only the 2 honest — statistics keeps what verification rejects");
  Alloc::os_release(region);
}

// ── (3) TFD-4 — the verified merge differs from the naive merge ──────────────────
test fn verified_merge_differs_from_naive_merge() effect Assert {
  let region = Alloc::os_acquire(1600000::usize);
  let pow3   = Alloc::slice(region, 0::usize, 72::usize);
  let lines  = Alloc::slice(region, 72::usize, 192::usize);
  let units  = Alloc::slice(region, 264::usize, 1536::usize);
  let cells  = Alloc::slice(region, 1800::usize, 72::usize);
  let outc   = Alloc::slice(region, 2088::usize, 157464::usize);
  let dist   = Alloc::slice(region, 159552::usize, 157464::usize);
  let best   = Alloc::slice(region, 317016::usize, 157464::usize);
  let ex     = Alloc::slice(region, 474480::usize, 949192::usize);
  let z      = Alloc::slice(region, 1423672::usize, 72::usize);
  let dz     = Alloc::slice(region, 1423744::usize, 72::usize);
  let final0 = Alloc::slice(region, 1423816::usize, 3456::usize);
  let final1 = Alloc::slice(region, 1427272::usize, 3456::usize);
  let final2 = Alloc::slice(region, 1430728::usize, 3456::usize);
  let final3 = Alloc::slice(region, 1434184::usize, 3456::usize);
  let sub2   = Alloc::slice(region, 1437640::usize, 3456::usize);
  let sub3   = Alloc::slice(region, 1441096::usize, 3456::usize);
  let vs     = Alloc::slice(region, 1448008::usize, 3456::usize);
  let ns     = Alloc::slice(region, 1451464::usize, 3456::usize);
  let vmerge = Alloc::slice(region, 1454920::usize, 3456::usize);
  let nmerge = Alloc::slice(region, 1458376::usize, 3456::usize);
  Fed::fill_pow3(pow3);
  Fed::fill_lines(lines);
  Fed::fill_units(lines, units);
  Fed::sweep(pow3, lines, cells, outc, dist, best);
  let nex = Fed::build_examples(pow3, lines, units, cells, best, ex);
  let a0 = Fed::train_range(ex, 0, 503, 17, 0 - 1, final0, sub3, z, dz);
  let a1 = Fed::train_range(ex, 503, 1005, 17, 0 - 1, final1, sub3, z, dz);
  let a2 = Fed::train_range(ex, 1005, 1508, 17, 0 - 1, final2, sub3, z, dz);
  let a3 = Fed::train_range(ex, 1508, 2010, 17, 1, final3, sub3, z, dz);
  let kstar = Fed::make_wrong_weights(final2, sub2);

  // Verified merge (Wh0+Wh1)>>1 over the two honest shards.
  let shift = Fed::ilog2(2);
  Assert::equal(shift, 1, "verified count 2 → merge shift 1 (exact power of two)");
  Fed::zero_head(vs);
  Fed::add_masked(vs, final0, 1);
  Fed::add_masked(vs, final1, 1);
  Fed::shr_into(vs, vmerge, shift);
  Assert::equal(Fed::whash(vmerge), 5158262737156228050, "verified merge hash anchor");
  Assert::equal(Fed::policy_correct(ex, nex, vmerge, z), 1756, "verified merge policy = 1756/2010 (MEASURED)");
  Assert::equal(Fed::wsum(vmerge), 0 - 77, "Σ Wh verified-merge = −77");

  // Naive merge (Σ four)>>2 over all four submissions.
  Fed::zero_head(ns);
  Fed::add_masked(ns, final0, 1);
  Fed::add_masked(ns, final1, 1);
  Fed::add_masked(ns, sub2, 1);
  Fed::add_masked(ns, sub3, 1);
  Fed::shr_into(ns, nmerge, Fed::ilog2(4));
  Assert::equal(Fed::whash(nmerge), 0 - 5439933701253037025, "naive merge hash anchor (13006810372456514591)");
  Assert::equal(Fed::policy_correct(ex, nex, nmerge, z), 1807, "naive merge policy = 1807/2010 (the trap: HIGHER yet unverified)");
  Assert::equal(Fed::regions_differ(vmerge, nmerge, 432), 1, "TFD-4: verified merge DIFFERS from naive merge (in weights)");
  Alloc::os_release(region);
}
