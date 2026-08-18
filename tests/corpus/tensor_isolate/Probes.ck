// Probes — the CkLang-native `test fn` surface of the isolate stone, in two halves.
// HALF ONE: the PURE logic — the hard-routing fold (`route_base`), the per-class
// truth pick + class predicate (`route_truth`/`is_class_a`), both partitions'
// single-class trajectories as scalar `step1` replays, the training-step recipe,
// and the verdict atoms (`bad`/`first`). HALF TWO: the MEMORY kernel — the
// single-class phases (the non-trained partition's SENTINEL survives bit-unchanged),
// the interleaved run (each partition FROZEN through the other class's steps — the
// per-step non-interference invariant — plus guard survival), the interleaved finals
// matching the ISOLATED single-class trajectories bit-for-bit, ISO-2 convergence +
// per-class counts, and the DV replay — asserted through CkLang's OWN `test fn`
// surface. Every test PASSES.
//
// THE PER-MODULE MEMORY WALL (the Back.ckh erratum, plan_training.md §6.5). A
// `test fn` may `os_acquire`/`Floor::store` directly and may call a CROSS-MODULE
// kernel that loads/stores per element (`Iso::run_schedule`, `Iso::fill_tags`) —
// those LOWER and run green. What still walls is a `Floor::load` emitted in THIS
// module; so every region READ routes through `Iso::lane` (one module boundary
// away). NO new intrinsic, NO floor change, NO `/`/exp/float — pure CkLang.

mod Probes

// ── HALF ONE: the pure logic (no memory) ─────────────────────────────────────

// THE HARD-ROUTING FOLD: a class tag (A = 0, B = 1) chooses a partition's base
// lane. The routing decision is a pure scalar fold — the whole isolation guarantee
// rides on this + an unconditional store to the chosen lane (the other partition
// never addressed).
test fn route_base_is_a_scalar_fold() effect Assert {
  Assert::equal(Iso::route_base(0, 1::usize, 3::usize), 1::usize, "class A → partition-A lane (1)");
  Assert::equal(Iso::route_base(1, 1::usize, 3::usize), 3::usize, "class B → partition-B lane (3)");
  Assert::equal(Iso::route_base(0, 0::usize, 1::usize), 0::usize, "class A → lane 0 (phase layout)");
  Assert::equal(Iso::route_base(1, 0::usize, 1::usize), 1::usize, "class B → lane 1 (phase layout)");
}

// The per-class TRUTH pick and the counting predicate: class A trains toward TA,
// class B toward TB; `is_class_a` distinguishes them for the dynamic count.
test fn route_truth_and_class_predicate() effect Assert {
  Assert::equal(Iso::route_truth(0, 4, 8), 4, "class A trains toward TA = 4");
  Assert::equal(Iso::route_truth(1, 4, 8), 8, "class B trains toward TB = 8");
  Assert::equal(Iso::is_class_a(0), true, "tag 0 is class A");
  Assert::equal(Iso::is_class_a(1), false, "tag 1 is class B");
}

// The class-A trajectory as nested scalar folds: chaining `step1` toward TA=4
// reproduces the hand curve [0,2,3,4,4] — the 4th step a no-op (already at target).
test fn class_A_trajectory_as_folds() effect Assert {
  let a1 = Iso::step1(0, 1, 4, 2);
  Assert::equal(a1, 2, "A: 0 → 2");
  let a2 = Iso::step1(a1, 1, 4, 2);
  Assert::equal(a2, 3, "A: 2 → 3");
  let a3 = Iso::step1(a2, 1, 4, 2);
  Assert::equal(a3, 4, "A: 3 → 4 (target TA)");
  let a4 = Iso::step1(a3, 1, 4, 2);
  Assert::equal(a4, 4, "A: 4 → 4 (no-op — converged, loss 0)");
}

// The class-B trajectory as nested scalar folds: chaining `step1` toward TB=8
// reproduces the hand curve [0,4,6,7,8] — a DIFFERENT capability, converging exactly.
test fn class_B_trajectory_as_folds() effect Assert {
  let b1 = Iso::step1(0, 1, 8, 2);
  Assert::equal(b1, 4, "B: 0 → 4");
  let b2 = Iso::step1(b1, 1, 8, 2);
  Assert::equal(b2, 6, "B: 4 → 6");
  let b3 = Iso::step1(b2, 1, 8, 2);
  Assert::equal(b3, 7, "B: 6 → 7");
  let b4 = Iso::step1(b3, 1, 8, 2);
  Assert::equal(b4, 8, "B: 7 → 8 (target TB)");
}

// The training-step recipe (the tensor_train cores composed): spot values across
// both class trajectories, plus the no-op at a converged weight.
test fn step1_is_the_training_recipe() effect Assert {
  Assert::equal(Iso::step1(0, 1, 4, 2), 2, "class-A first step");
  Assert::equal(Iso::step1(0, 1, 8, 2), 4, "class-B first step (different target)");
  Assert::equal(Iso::step1(4, 1, 4, 2), 4, "at target TA → no-op (dw = 0)");
  Assert::equal(Iso::step1(8, 1, 8, 2), 8, "at target TB → no-op (dw = 0)");
}

// The verdict atoms: `bad` returns 0 on bit-equality (the partition matched), the
// failure `code` otherwise; `first` keeps the earliest failure.
test fn verdict_atoms() effect Assert {
  Assert::equal(Iso::bad(555, 555, 11), 0, "sentinel survived → 0");
  Assert::equal(Iso::bad(4, 555, 11), 11, "a mismatch where equality was required → the code");
  Assert::equal(Iso::first(0, 18), 18, "first: no prior failure → take next");
  Assert::equal(Iso::first(11, 18), 11, "first: an earlier failure wins");
}

// ── HALF TWO: the MEMORY kernel, natively tested ─────────────────────────────

// ISO-1a: train ONLY the 4 class-A samples over a model whose partition B carries a
// 555 SENTINEL (recognizable, not zero — the ATT-2 lesson). Partition A learns
// (0→2→3→4); partition B's word is bit-UNCHANGED at 555 through the whole phase, and
// its snapshot history is a flat 555 — class-A training NEVER touched partition B.
test fn single_class_A_phase_leaves_partition_B_sentinel_untouched() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let model = Alloc::slice(region, 0::usize, 16::usize);    // lane0 = WA, lane1 = WB
  let tags  = Alloc::slice(region, 16::usize, 32::usize);
  let ha    = Alloc::slice(region, 48::usize, 40::usize);
  let hb    = Alloc::slice(region, 88::usize, 40::usize);
  let st    = Alloc::slice(region, 128::usize, 16::usize);
  Iso::fill_tags(tags, 4::usize, 0);
  Iso::put(model, 0::usize, 0);
  Iso::put(model, 1::usize, 555);
  Iso::run_schedule(model, 0::usize, 1::usize, tags, 4::usize, 4, 8, 2, ha, hb, st);
  Assert::equal(Iso::lane(model, 0::usize), 4, "partition A learned TA = 4 in isolation");
  Assert::equal(Iso::lane(model, 1::usize), 555, "partition B bit-unchanged (sentinel 555 survived)");
  Assert::equal(Iso::lane(hb, 0::usize), 555, "hist B init = 555");
  Assert::equal(Iso::lane(hb, 4::usize), 555, "hist B final = 555 (flat — B never routed)");
  Assert::equal(Iso::lane(st, 0::usize), 4, "count A = 4 (all four samples routed to A)");
  Assert::equal(Iso::lane(st, 1::usize), 0, "count B = 0 (partition B never addressed)");
  Alloc::os_release(region);
}

// ISO-1b: symmetric — train ONLY the 4 class-B samples, partition A seeded 444.
// Partition B learns (0→4→6→7→8); partition A's word is bit-unchanged at 444.
test fn single_class_B_phase_leaves_partition_A_sentinel_untouched() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let model = Alloc::slice(region, 0::usize, 16::usize);
  let tags  = Alloc::slice(region, 16::usize, 32::usize);
  let ha    = Alloc::slice(region, 48::usize, 40::usize);
  let hb    = Alloc::slice(region, 88::usize, 40::usize);
  let st    = Alloc::slice(region, 128::usize, 16::usize);
  Iso::fill_tags(tags, 4::usize, 1);
  Iso::put(model, 0::usize, 444);
  Iso::put(model, 1::usize, 0);
  Iso::run_schedule(model, 0::usize, 1::usize, tags, 4::usize, 4, 8, 2, ha, hb, st);
  Assert::equal(Iso::lane(model, 1::usize), 8, "partition B learned TB = 8 in isolation");
  Assert::equal(Iso::lane(model, 0::usize), 444, "partition A bit-unchanged (sentinel 444 survived)");
  Assert::equal(Iso::lane(ha, 4::usize), 444, "hist A final = 444 (flat — A never routed)");
  Assert::equal(Iso::lane(st, 0::usize), 0, "count A = 0 (partition A never addressed)");
  Assert::equal(Iso::lane(st, 1::usize), 4, "count B = 4");
  Alloc::os_release(region);
}

// ISO-1c (the crown): the INTERLEAVED run [A,A,B,A,B,B,A,B] freezes each partition
// through the OTHER class's steps — the per-step non-interference invariant read off
// the snapshot histories — while the guard lanes flanking the partitions survive
// bit-unchanged. histA = [0,2,3,3,4,4,4,4,4]; histB = [0,0,0,4,4,6,7,7,8]: at each
// class-B step WA equals its prior value, at each class-A step WB equals its prior.
test fn interleaved_run_freezes_each_partition_during_the_other_class() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let model = Alloc::slice(region, 0::usize, 40::usize);    // [g0,WA,gM,WB,g1]
  let tags  = Alloc::slice(region, 40::usize, 64::usize);
  let ha    = Alloc::slice(region, 104::usize, 72::usize);
  let hb    = Alloc::slice(region, 176::usize, 72::usize);
  let st    = Alloc::slice(region, 248::usize, 16::usize);
  // schedule [0,0,1,0,1,1,0,1]
  Iso::put(tags, 0::usize, 0); Iso::put(tags, 1::usize, 0); Iso::put(tags, 2::usize, 1); Iso::put(tags, 3::usize, 0);
  Iso::put(tags, 4::usize, 1); Iso::put(tags, 5::usize, 1); Iso::put(tags, 6::usize, 0); Iso::put(tags, 7::usize, 1);
  Iso::put(model, 0::usize, 707); Iso::put(model, 1::usize, 0); Iso::put(model, 2::usize, 717);
  Iso::put(model, 3::usize, 0);   Iso::put(model, 4::usize, 727);
  Iso::run_schedule(model, 1::usize, 3::usize, tags, 8::usize, 4, 8, 2, ha, hb, st);
  // finals match each partition's own class trajectory.
  Assert::equal(Iso::lane(model, 1::usize), 4, "WA final = 4 (its own class-A trajectory)");
  Assert::equal(Iso::lane(model, 3::usize), 8, "WB final = 8 (its own class-B trajectory)");
  // guards flanking the partitions bit-unchanged (layout safety — the CMP-2 trick).
  Assert::equal(Iso::lane(model, 0::usize), 707, "guard g0 (left of WA) bit-unchanged");
  Assert::equal(Iso::lane(model, 2::usize), 717, "guard gM (between WA/WB) bit-unchanged");
  Assert::equal(Iso::lane(model, 4::usize), 727, "guard g1 (right of WB) bit-unchanged");
  // WA snapshot history and the freeze-during-B invariant.
  Assert::equal(Iso::lane(ha, 2::usize), 3, "WA after step 1 = 3 (class-A)");
  Assert::equal(Iso::lane(ha, 3::usize), Iso::lane(ha, 2::usize), "WA frozen through step 2 (class B)");
  Assert::equal(Iso::lane(ha, 5::usize), Iso::lane(ha, 4::usize), "WA frozen through step 4 (class B)");
  Assert::equal(Iso::lane(ha, 6::usize), Iso::lane(ha, 5::usize), "WA frozen through step 5 (class B)");
  Assert::equal(Iso::lane(ha, 8::usize), Iso::lane(ha, 7::usize), "WA frozen through step 7 (class B)");
  // WB snapshot history and the freeze-during-A invariant.
  Assert::equal(Iso::lane(hb, 3::usize), 4, "WB after step 2 = 4 (class-B)");
  Assert::equal(Iso::lane(hb, 1::usize), Iso::lane(hb, 0::usize), "WB frozen through step 0 (class A)");
  Assert::equal(Iso::lane(hb, 2::usize), Iso::lane(hb, 1::usize), "WB frozen through step 1 (class A)");
  Assert::equal(Iso::lane(hb, 4::usize), Iso::lane(hb, 3::usize), "WB frozen through step 3 (class A)");
  Assert::equal(Iso::lane(hb, 7::usize), Iso::lane(hb, 6::usize), "WB frozen through step 6 (class A)");
  Alloc::os_release(region);
}

// ISO-1c (equality witness): the interleaved partition finals BIT-EQUAL the finals
// of the ISOLATED single-class phases — each partition's trajectory is a function of
// its own class's samples ONLY, so interleaving coupled nothing. Run all three
// (A-only, B-only, interleaved) and assert wa_i == wa_aonly, wb_i == wb_bonly.
test fn interleaved_matches_isolated_single_class_trajectories() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  // A-only phase.
  let ma = Alloc::slice(region, 0::usize, 16::usize);
  let ta = Alloc::slice(region, 16::usize, 32::usize);
  let ha_a = Alloc::slice(region, 48::usize, 40::usize);
  let hb_a = Alloc::slice(region, 88::usize, 40::usize);
  let sa = Alloc::slice(region, 128::usize, 16::usize);
  // B-only phase.
  let mb = Alloc::slice(region, 144::usize, 16::usize);
  let tb = Alloc::slice(region, 160::usize, 32::usize);
  let ha_b = Alloc::slice(region, 192::usize, 40::usize);
  let hb_b = Alloc::slice(region, 232::usize, 40::usize);
  let sb = Alloc::slice(region, 272::usize, 16::usize);
  // interleaved.
  let mi = Alloc::slice(region, 288::usize, 40::usize);
  let tf = Alloc::slice(region, 328::usize, 64::usize);
  let ha_i = Alloc::slice(region, 392::usize, 72::usize);
  let hb_i = Alloc::slice(region, 464::usize, 72::usize);
  let si = Alloc::slice(region, 536::usize, 16::usize);
  // A-only.
  Iso::fill_tags(ta, 4::usize, 0);
  Iso::put(ma, 0::usize, 0); Iso::put(ma, 1::usize, 555);
  Iso::run_schedule(ma, 0::usize, 1::usize, ta, 4::usize, 4, 8, 2, ha_a, hb_a, sa);
  // B-only.
  Iso::fill_tags(tb, 4::usize, 1);
  Iso::put(mb, 0::usize, 444); Iso::put(mb, 1::usize, 0);
  Iso::run_schedule(mb, 0::usize, 1::usize, tb, 4::usize, 4, 8, 2, ha_b, hb_b, sb);
  // interleaved.
  Iso::put(tf, 0::usize, 0); Iso::put(tf, 1::usize, 0); Iso::put(tf, 2::usize, 1); Iso::put(tf, 3::usize, 0);
  Iso::put(tf, 4::usize, 1); Iso::put(tf, 5::usize, 1); Iso::put(tf, 6::usize, 0); Iso::put(tf, 7::usize, 1);
  Iso::put(mi, 0::usize, 707); Iso::put(mi, 1::usize, 0); Iso::put(mi, 2::usize, 717);
  Iso::put(mi, 3::usize, 0);   Iso::put(mi, 4::usize, 727);
  Iso::run_schedule(mi, 1::usize, 3::usize, tf, 8::usize, 4, 8, 2, ha_i, hb_i, si);
  Assert::equal(Iso::lane(mi, 1::usize), Iso::lane(ma, 0::usize), "interleaved WA == A-only WA (no coupling)");
  Assert::equal(Iso::lane(mi, 3::usize), Iso::lane(mb, 1::usize), "interleaved WB == B-only WB (no coupling)");
  Assert::equal(Iso::lane(mi, 1::usize), 4, "and both are the class-A optimum 4");
  Assert::equal(Iso::lane(mi, 3::usize), 8, "and both are the class-B optimum 8");
  Alloc::os_release(region);
}

// ISO-2: isolation did not lobotomize — in the interleaved run BOTH partitions
// converge exactly (loss 0 for each class), and the per-class step counts are the
// closed-form 4 and 4 (countA + countB = N = 8), counted dynamically.
test fn interleaved_convergence_and_per_class_counts() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let model = Alloc::slice(region, 0::usize, 40::usize);
  let tags  = Alloc::slice(region, 40::usize, 64::usize);
  let ha    = Alloc::slice(region, 104::usize, 72::usize);
  let hb    = Alloc::slice(region, 176::usize, 72::usize);
  let st    = Alloc::slice(region, 248::usize, 16::usize);
  Iso::put(tags, 0::usize, 0); Iso::put(tags, 1::usize, 0); Iso::put(tags, 2::usize, 1); Iso::put(tags, 3::usize, 0);
  Iso::put(tags, 4::usize, 1); Iso::put(tags, 5::usize, 1); Iso::put(tags, 6::usize, 0); Iso::put(tags, 7::usize, 1);
  Iso::put(model, 0::usize, 707); Iso::put(model, 1::usize, 0); Iso::put(model, 2::usize, 717);
  Iso::put(model, 3::usize, 0);   Iso::put(model, 4::usize, 727);
  Iso::run_schedule(model, 1::usize, 3::usize, tags, 8::usize, 4, 8, 2, ha, hb, st);
  let wa = Iso::lane(model, 1::usize);
  let wb = Iso::lane(model, 3::usize);
  Assert::equal(Tensor::loss(Tensor::err_of(wa, 4)), 0, "class A converged (loss 0)");
  Assert::equal(Tensor::loss(Tensor::err_of(wb, 8)), 0, "class B converged (loss 0)");
  Assert::equal(Iso::lane(st, 0::usize), 4, "count A = 4 (closed form)");
  Assert::equal(Iso::lane(st, 1::usize), 4, "count B = 4 (closed form)");
  Alloc::os_release(region);
}

// DV: the interleaved run is a deterministic artifact — run it TWICE in-process
// over freshly-seeded models; the outcome words (both partition finals) are
// bit-identical.
test fn pipeline_is_deterministic() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let m1 = Alloc::slice(region, 0::usize, 40::usize);
  let t1 = Alloc::slice(region, 40::usize, 64::usize);
  let ha1 = Alloc::slice(region, 104::usize, 72::usize);
  let hb1 = Alloc::slice(region, 176::usize, 72::usize);
  let s1 = Alloc::slice(region, 248::usize, 16::usize);
  let m2 = Alloc::slice(region, 264::usize, 40::usize);
  let t2 = Alloc::slice(region, 304::usize, 64::usize);
  let ha2 = Alloc::slice(region, 368::usize, 72::usize);
  let hb2 = Alloc::slice(region, 440::usize, 72::usize);
  let s2 = Alloc::slice(region, 512::usize, 16::usize);
  Iso::put(t1, 0::usize, 0); Iso::put(t1, 1::usize, 0); Iso::put(t1, 2::usize, 1); Iso::put(t1, 3::usize, 0);
  Iso::put(t1, 4::usize, 1); Iso::put(t1, 5::usize, 1); Iso::put(t1, 6::usize, 0); Iso::put(t1, 7::usize, 1);
  Iso::put(t2, 0::usize, 0); Iso::put(t2, 1::usize, 0); Iso::put(t2, 2::usize, 1); Iso::put(t2, 3::usize, 0);
  Iso::put(t2, 4::usize, 1); Iso::put(t2, 5::usize, 1); Iso::put(t2, 6::usize, 0); Iso::put(t2, 7::usize, 1);
  Iso::put(m1, 0::usize, 707); Iso::put(m1, 1::usize, 0); Iso::put(m1, 2::usize, 717); Iso::put(m1, 3::usize, 0); Iso::put(m1, 4::usize, 727);
  Iso::put(m2, 0::usize, 707); Iso::put(m2, 1::usize, 0); Iso::put(m2, 2::usize, 717); Iso::put(m2, 3::usize, 0); Iso::put(m2, 4::usize, 727);
  Iso::run_schedule(m1, 1::usize, 3::usize, t1, 8::usize, 4, 8, 2, ha1, hb1, s1);
  Iso::run_schedule(m2, 1::usize, 3::usize, t2, 8::usize, 4, 8, 2, ha2, hb2, s2);
  Assert::equal(Iso::lane(m2, 1::usize), Iso::lane(m1, 1::usize), "WA final identical across two in-process runs");
  Assert::equal(Iso::lane(m2, 3::usize), Iso::lane(m1, 3::usize), "WB final identical — the pipeline is deterministic");
  Alloc::os_release(region);
}
