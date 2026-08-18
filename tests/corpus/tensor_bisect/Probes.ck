// Probes — the CkLang-native `test fn` surface of the bisect stone, in two halves.
// HALF ONE: the PURE logic — the bisection index arithmetic (`mid`, the loop-count
// walk), the training-step recipe (`step1`), the divergence-scan fold
// (`keep_first_diff`), and the verdict atoms (`bad`/`bad_ne`/`first`). HALF TWO:
// the MEMORY kernels — the clean replay reproduces the recorded history
// bit-exactly, the corrupted run first differs at exactly c, the full bisection
// loop lands on c with the derived replay count, and the whole procedure is
// deterministic (run twice in-process, identical outcome words) — asserted through
// CkLang's OWN `test fn` surface, over regions a `test fn` acquires and fills.
// Every test below PASSES.
//
// THE PER-MODULE MEMORY WALL (the Back.ckh erratum, plan_training.md §6.5). A
// `test fn` may `os_acquire`/`Floor::store` directly and may call a CROSS-MODULE
// kernel that loads/stores per element (`Tensor::dot`, `Tensor::backward_dot`,
// `Tensor::sgd_update`, `Bis::run_schedule`, `Bis::scan_diff`, `Bis::bisect`) —
// those LOWER and run green. What still walls is a `Floor::load` emitted in THIS
// module; so every region READ routes through `Bis::lane` (one module boundary
// away). NO new intrinsic, NO floor change, NO `/`/exp/float — pure CkLang.

mod Probes

// ── HALF ONE: the pure logic (no memory) ─────────────────────────────────────

// The bisection MIDPOINT arithmetic — the exact walk for N=8, c=5. `mid` is the
// sanctioned `(lo+hi)>>1` shift; the three probes 4, 6, 5 are the loop-count law
// made concrete (an interval width 8 → 4 → 2 → 1 is 3 = ⌈log2 8⌉ halvings).
test fn midpoint_and_bisection_index_walk() effect Assert {
  Assert::equal(Bis::mid(0::usize, 8::usize), 4::usize, "mid(0,8) = 4 — first probe");
  Assert::equal(Bis::mid(4::usize, 8::usize), 6::usize, "mid(4,8) = 6 — second probe (differs → hi=6)");
  Assert::equal(Bis::mid(4::usize, 6::usize), 5::usize, "mid(4,6) = 5 — third probe, lands on c");
  Assert::equal(Bis::mid(0::usize, 2::usize), 1::usize, "mid over the final width-2 interval");
}

// The training-step recipe as a pure fold: the clean tensor_train curve, and the
// corrupted step at c. `step1(31,1,0,2) = 16` (vs the clean `step1(31,1,32,2) = 32`)
// IS the divergence bit-event, computed as scalars.
test fn step1_is_the_training_recipe() effect Assert {
  Assert::equal(Bis::step1(0, 1, 32, 2), 16, "clean W 0 →(truth 32)→ 16");
  Assert::equal(Bis::step1(30, 1, 32, 2), 31, "clean W 30 → 31");
  Assert::equal(Bis::step1(31, 1, 32, 2), 32, "clean W 31 → 32 — converged (arith-shift floor lands exactly)");
  Assert::equal(Bis::step1(31, 1, 0, 2), 16, "corrupted W 31 →(truth 0)→ 16 — the divergence step");
}

// The divergence-scan fold: `found` seeds at the sentinel (= N+1 = 9); the first
// `differ` latches `cur` (= c+1) and every later step keeps it (first-diff-wins).
test fn divergence_scan_fold() effect Assert {
  Assert::equal(Bis::keep_first_diff(9::usize, 4::usize, false, 9::usize), 9::usize, "no diff at 4 → still not found");
  Assert::equal(Bis::keep_first_diff(9::usize, 6::usize, true, 9::usize), 6::usize, "first diff at 6 → latch 6 (= c+1)");
  Assert::equal(Bis::keep_first_diff(6::usize, 7::usize, true, 9::usize), 6::usize, "already found → keep the earliest (6)");
}

// The verdict atoms: `bad` returns 0 on bit-equality (agreement), `bad_ne` returns
// 0 on a DIFFERENCE (the divergence bit-event), `first` keeps the earliest failure.
test fn verdict_atoms() effect Assert {
  Assert::equal(Bis::bad(31, 31, 12), 0, "bit-equal → 0 (histories agree)");
  Assert::equal(Bis::bad(32, 16, 12), 12, "a divergence where equality was required → the code");
  Assert::equal(Bis::bad_ne(32, 16, 13), 0, "differ → 0 (the divergence bit-event fired)");
  Assert::equal(Bis::bad_ne(31, 31, 13), 13, "equal where a difference was required → the code");
  Assert::equal(Bis::first(0, 16), 16, "first: no prior failure → take next");
  Assert::equal(Bis::first(11, 16), 11, "first: an earlier failure wins");
}

// ── HALF TWO: the MEMORY kernels, natively tested ────────────────────────────

// THE BRIDGE (faithful reuse): one length-1 Region-kernel training step —
// `Tensor::dot` → `err_of`/`dloss` → `Tensor::backward_dot` → `Tensor::sgd_update`,
// the exact tensor_train recipe — computes the SAME word as the pure `step1`, to
// the bit. So `step1` (which run_schedule uses) IS the training step, not a
// look-alike; the single-weight schedule collapses the Region loop legitimately.
test fn single_step_matches_region_kernels() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let w  = Alloc::slice(region, 0::usize, 8::usize);
  let x  = Alloc::slice(region, 8::usize, 8::usize);
  let dw = Alloc::slice(region, 16::usize, 8::usize);
  let dx = Alloc::slice(region, 24::usize, 8::usize);
  Bis::put(w, 0::usize, 31); Bis::put(x, 0::usize, 1);
  let pred = Tensor::dot(w, x, 1::usize);
  let err = Tensor::err_of(pred, 0);
  let dy = Tensor::dloss(err);
  Tensor::backward_dot(w, x, dy, dw, dx, 1::usize);
  Tensor::sgd_update(w, dw, 1::usize, 2);
  let region_next = Bis::lane(w, 0::usize);
  Assert::equal(region_next, 16, "region kernels: W 31 →(truth 0, lr 2)→ 16");
  Assert::equal(Bis::step1(31, 1, 0, 2), region_next, "step1 == dot+backward_dot+sgd_update (faithful reuse, bit-exact)");
  Alloc::os_release(region);
}

// CLEAN replay reproduces the recorded history bit-exactly: a `test fn` acquires a
// region, runs the clean schedule (corrupt_idx = N, out of range), and reads back
// through `Bis` — the canonical tensor_train curve W = [0,16,24,28,30,31,32,32,32].
test fn clean_replay_reproduces_recorded_history() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let w = Alloc::slice(region, 0::usize, 8::usize);
  let hist = Alloc::slice(region, 8::usize, 72::usize);
  Bis::run_schedule(w, hist, 32, 8::usize, 0, 8::usize, 2);
  Assert::equal(Bis::lane(hist, 0::usize), 0, "W_0 = 0");
  Assert::equal(Bis::lane(hist, 1::usize), 16, "W_1 = 16");
  Assert::equal(Bis::lane(hist, 4::usize), 30, "W_4 = 30");
  Assert::equal(Bis::lane(hist, 5::usize), 31, "W_5 = 31");
  Assert::equal(Bis::lane(hist, 8::usize), 32, "W_8 = 32 — the clean curve converged");
  Alloc::os_release(region);
}

// The CORRUPTED run first differs at EXACTLY c: bit-equal through step c (index 5),
// first divergence at c+1 (index 6: 16 vs the clean 32), persistent to the end
// (28 vs 32), and the scan finds the divergence index exactly.
test fn corrupted_run_first_differs_at_c() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let w = Alloc::slice(region, 0::usize, 8::usize);
  let clean = Alloc::slice(region, 8::usize, 72::usize);
  let corr = Alloc::slice(region, 80::usize, 72::usize);
  Bis::run_schedule(w, clean, 32, 8::usize, 0, 8::usize, 2);
  Bis::run_schedule(w, corr, 32, 5::usize, 0, 8::usize, 2);
  Assert::equal(Bis::lane(corr, 5::usize), Bis::lane(clean, 5::usize), "bit-equal AT step c (index 5 = last agreement)");
  Assert::equal(Bis::lane(corr, 6::usize), 16, "corrupted W'_6 = 16 (clean was 32) — FIRST divergence at c+1");
  Assert::equal(Bis::lane(corr, 8::usize), 28, "corrupted final W'_8 = 28 — divergence persists (bad behavior)");
  Assert::equal(Bis::scan_diff(clean, corr, 9::usize, 9::usize), 6::usize, "scan finds the divergence at exactly c+1 = 6");
  Alloc::os_release(region);
}

// THE BISECTION LOOP (BIS-2, the crown): record the clean reference, then run the
// CkLang bisection — replay-to-midpoint + bit-compare — over the corrupted
// schedule. It lands on the culprit c = 5 in exactly ⌈log2 8⌉ = 3 replays, with the
// closed-form 15 total replayed steps.
test fn bisection_lands_on_culprit_in_log2n_replays() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let w = Alloc::slice(region, 0::usize, 8::usize);
  let clean = Alloc::slice(region, 8::usize, 72::usize);
  let scratch = Alloc::slice(region, 80::usize, 72::usize);
  let out = Alloc::slice(region, 152::usize, 24::usize);
  Bis::run_schedule(w, clean, 32, 8::usize, 0, 8::usize, 2);
  Bis::bisect(clean, w, scratch, out, 32, 5::usize, 0, 2, 8::usize);
  Assert::equal(Bis::lane(out, 0::usize), 5, "bisection lands on the culprit c = 5");
  Assert::equal(Bis::lane(out, 1::usize), 3, "replay count == ceil(log2 8) = 3");
  Assert::equal(Bis::lane(out, 2::usize), 15, "total replayed steps == closed-form 15 = 4+6+5");
  Alloc::os_release(region);
}

// Determinism of the whole procedure: run the bisection TWICE in-process over the
// same recorded reference — the three outcome words (culprit / replays / steps) are
// bit-identical. The debugging procedure is itself a deterministic artifact.
test fn bisection_is_deterministic() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let w = Alloc::slice(region, 0::usize, 8::usize);
  let clean = Alloc::slice(region, 8::usize, 72::usize);
  let scratch = Alloc::slice(region, 80::usize, 72::usize);
  let out1 = Alloc::slice(region, 152::usize, 24::usize);
  let out2 = Alloc::slice(region, 176::usize, 24::usize);
  Bis::run_schedule(w, clean, 32, 8::usize, 0, 8::usize, 2);
  Bis::bisect(clean, w, scratch, out1, 32, 5::usize, 0, 2, 8::usize);
  Bis::bisect(clean, w, scratch, out2, 32, 5::usize, 0, 2, 8::usize);
  Assert::equal(Bis::lane(out2, 0::usize), Bis::lane(out1, 0::usize), "culprit identical across two in-process runs");
  Assert::equal(Bis::lane(out2, 1::usize), Bis::lane(out1, 1::usize), "replay count identical");
  Assert::equal(Bis::lane(out2, 2::usize), Bis::lane(out1, 2::usize), "total steps identical — the procedure is deterministic");
  Alloc::os_release(region);
}
