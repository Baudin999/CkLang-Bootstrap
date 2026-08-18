// Probes — the CkLang-native `test fn` surface of the unlearn stone, in two halves.
// HALF ONE: the PURE logic — the checkpoint-index arithmetic (`resume_step`,
// `resume_cp`, `is_boundary`), the influence-delta fold, the training-step recipe
// (`step1`), the skip-schedule walk as scalar folds, and the verdict atoms
// (`bad`/`bad_ne`/`first`). HALF TWO: the MEMORY kernels — the checkpoint snapshot
// law (checkpoints match the recorded hand trajectory at j·K), resume-from-
// checkpoint reproduces the original suffix bit-exactly (the RESUME LAW — proven
// BEFORE the unlearning claim rides on it), the unlearn-equals-from-scratch
// bit-identity, the checkpoint-spaced bisection (BIS-3), and the determinism
// replay — asserted through CkLang's OWN `test fn` surface. Every test PASSES.
//
// THE PER-MODULE MEMORY WALL (the Back.ckh erratum, plan_training.md §6.5). A
// `test fn` may `os_acquire`/`Floor::store` directly and may call a CROSS-MODULE
// kernel that loads/stores per element (`Tensor::sgd_step`, `Unl::run_schedule`,
// `Unl::unlearn`, `Unl::bisect_cp`) — those LOWER and run green. What still walls
// is a `Floor::load` emitted in THIS module; so every region READ routes through
// `Unl::lane` (one module boundary away). NO new intrinsic, NO floor change, NO
// `/`/exp/float — pure CkLang.

mod Probes

// ── HALF ONE: the pure logic (no memory) ─────────────────────────────────────

// The checkpoint-INDEX arithmetic — the resume point derived WITHOUT division as
// `(u>>log2K)<<log2K` (clear the low bits). Probed at several u for K=2 and K=4:
// the resume step is the largest multiple of K that is ≤ u, and the array index is
// `u>>log2K`. This IS the ⌊u/K⌋·K law made concrete for the u=5 unlearn (→ step 4,
// cp[2]).
test fn checkpoint_index_arithmetic() effect Assert {
  Assert::equal(Unl::resume_step(5::usize, 1::usize), 4::usize, "K=2: resume step ⌊5/2⌋·2 = 4 (the unlearn point)");
  Assert::equal(Unl::resume_step(6::usize, 1::usize), 6::usize, "K=2: 6 is itself a boundary → 6");
  Assert::equal(Unl::resume_step(7::usize, 1::usize), 6::usize, "K=2: ⌊7/2⌋·2 = 6");
  Assert::equal(Unl::resume_step(3::usize, 2::usize), 0::usize, "K=4: ⌊3/4⌋·4 = 0");
  Assert::equal(Unl::resume_step(5::usize, 2::usize), 4::usize, "K=4: ⌊5/4⌋·4 = 4");
  Assert::equal(Unl::resume_cp(5::usize, 1::usize), 2::usize, "K=2: resume cp array index ⌊5/2⌋ = 2");
  Assert::equal(Unl::resume_cp(7::usize, 2::usize), 1::usize, "K=4: ⌊7/4⌋ = 1");
}

// The checkpoint-BOUNDARY test — a multiple of K by shift, no `%`: true at
// 0,2,4,6 for K=2 (where cp[0..3] are taken), false at the odd steps (which land
// on the dump lane).
test fn checkpoint_boundary_test() effect Assert {
  Assert::equal(Unl::is_boundary(0::usize, 1::usize), true, "0 is a K=2 boundary → cp[0]");
  Assert::equal(Unl::is_boundary(4::usize, 1::usize), true, "4 is a K=2 boundary → cp[2]");
  Assert::equal(Unl::is_boundary(5::usize, 1::usize), false, "5 is NOT a boundary → dump lane");
  Assert::equal(Unl::is_boundary(6::usize, 1::usize), true, "6 is a K=2 boundary → cp[3]");
  Assert::equal(Unl::is_boundary(4::usize, 2::usize), true, "4 is a K=4 boundary");
  Assert::equal(Unl::is_boundary(2::usize, 2::usize), false, "2 is NOT a K=4 boundary");
}

// The influence-delta fold: `original − unlearned` — "what that sample did." The
// unlearn removes an outlier whose mark is 8; a vacuous unlearn (equal finals)
// would fold to 0.
test fn influence_delta_fold() effect Assert {
  Assert::equal(Unl::influence(40, 32), 8, "influence = original 40 − unlearned 32 = 8 (nonzero — the sample mattered)");
  Assert::equal(Unl::influence(32, 32), 0, "equal finals → 0 (a vacuous unlearn)");
  Assert::equal(Unl::influence(64, 40), 24, "the delta is a plain difference of hand constants");
}

// The training-step recipe as a pure fold: the schedule's key transitions,
// computed as scalars. `step1(31,1,96,2) = 64` IS the outlier's deflection;
// `step1(30,1,32,2) = 31` is the first replayed suffix step.
test fn step1_is_the_training_recipe() effect Assert {
  Assert::equal(Unl::step1(0, 1, 32, 2), 16, "clean W 0 →(truth 32)→ 16");
  Assert::equal(Unl::step1(30, 1, 32, 2), 31, "W 30 →(truth 32)→ 31 — the first suffix step");
  Assert::equal(Unl::step1(31, 1, 96, 2), 64, "W 31 →(outlier truth 96)→ 64 — u's deflection");
  Assert::equal(Unl::step1(64, 1, 32, 2), 48, "W 64 →(truth 32)→ 48 — the correction begins");
}

// The SKIP-schedule walk as nested scalar folds: chaining `step1` reproduces BOTH
// finals — WITH u the deflection persists to 40; WITHOUT u (skip at 5: pass W
// through) the weight lands on the clean optimum 32. The whole schedule is this
// one recipe folded eight times.
test fn skip_schedule_walk_as_folds() effect Assert {
  // WITH u: 0→16→24→28→30→31→64→48→40 (steps 5 uses the outlier truth 96).
  let w5 = Unl::step1(Unl::step1(Unl::step1(Unl::step1(Unl::step1(0, 1, 32, 2), 1, 32, 2), 1, 32, 2), 1, 32, 2), 1, 32, 2);
  Assert::equal(w5, 31, "prefix fold: W_5 = 31 (steps 0..4, shared by both runs)");
  let w_with = Unl::step1(Unl::step1(Unl::step1(w5, 1, 96, 2), 1, 32, 2), 1, 32, 2);
  Assert::equal(w_with, 40, "WITH u: 31 →96→ 64 →32→ 48 →32→ 40 (the outlier persists)");
  // WITHOUT u: skip step 5 (W passes through), then apply 6,7.
  let w_without = Unl::step1(Unl::step1(w5, 1, 32, 2), 1, 32, 2);
  Assert::equal(w_without, 32, "WITHOUT u: 31 →(skip)→ 31 →32→ 32 →32→ 32 (the clean optimum)");
  Assert::equal(Unl::influence(w_with, w_without), 8, "the fold-derived influence delta = 8");
}

// The verdict atoms: `bad` returns 0 on bit-equality (the unlearn matched), `bad_ne`
// returns 0 on a DIFFERENCE (non-vacuity: the sample mattered), `first` keeps the
// earliest failure.
test fn verdict_atoms() effect Assert {
  Assert::equal(Unl::bad(32, 32, 13), 0, "unlearned == from-scratch → 0");
  Assert::equal(Unl::bad(31, 32, 13), 13, "a mismatch where equality was required → the code");
  Assert::equal(Unl::bad_ne(40, 32, 16), 0, "original != unlearned → 0 (non-vacuity witness)");
  Assert::equal(Unl::bad_ne(32, 32, 16), 16, "equal where a difference was required → the code");
  Assert::equal(Unl::first(0, 15), 15, "first: no prior failure → take next");
  Assert::equal(Unl::first(11, 15), 11, "first: an earlier failure wins");
}

// ── HALF TWO: the MEMORY kernels, natively tested ────────────────────────────

// THE CHECKPOINT SNAPSHOT LAW: a `test fn` acquires a region, trains the original
// schedule, and the SPARSE checkpoints match the recorded hand trajectory at each
// boundary j·K — cp[j] == hist[j·K] == the hand constant. The durable artifact is
// faithful.
test fn checkpoint_snapshot_law() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let truths = Alloc::slice(region, 0::usize, 64::usize);
  let w = Alloc::slice(region, 64::usize, 8::usize);
  let hist = Alloc::slice(region, 72::usize, 72::usize);
  let cp = Alloc::slice(region, 144::usize, 40::usize);
  let stats = Alloc::slice(region, 184::usize, 16::usize);
  Unl::load_dataset(truths);
  Unl::run_schedule(w, hist, cp, stats, truths, 8::usize, 8::usize, 2, 1::usize, 4::usize);
  Assert::equal(Unl::lane(cp, 0::usize), 0, "cp[0] = W_0 = 0");
  Assert::equal(Unl::lane(cp, 1::usize), 24, "cp[1] = W_2 = 24");
  Assert::equal(Unl::lane(cp, 2::usize), 30, "cp[2] = W_4 = 30 (the resume point)");
  Assert::equal(Unl::lane(cp, 3::usize), 64, "cp[3] = W_6 = 64");
  Assert::equal(Unl::lane(cp, 1::usize), Unl::lane(hist, 2::usize), "cp[1] == hist[2] (snapshot faithful at 2·K)");
  Assert::equal(Unl::lane(cp, 2::usize), Unl::lane(hist, 4::usize), "cp[2] == hist[4] (snapshot faithful at 4)");
  Assert::equal(Unl::lane(stats, 0::usize), 40, "original final W_8 = 40 (the outlier persists)");
  Alloc::os_release(region);
}

// THE RESUME LAW (proven BEFORE the unlearning claim rides on it): resuming from a
// sparse checkpoint and replaying reproduces the original suffix bit-exactly.
// Reconstruct W_5 (1 replay step from cp[2]), W_6 (0 steps from cp[3]) and W_4
// (0 steps from cp[2]) — each equals the recorded hand trajectory. cp + replay ≡
// the full run from 0.
test fn resume_from_checkpoint_reproduces_suffix() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let truths = Alloc::slice(region, 0::usize, 64::usize);
  let w = Alloc::slice(region, 64::usize, 8::usize);
  let hist = Alloc::slice(region, 72::usize, 72::usize);
  let cp = Alloc::slice(region, 144::usize, 40::usize);
  let stats = Alloc::slice(region, 184::usize, 16::usize);
  Unl::load_dataset(truths);
  Unl::run_schedule(w, hist, cp, stats, truths, 8::usize, 8::usize, 2, 1::usize, 4::usize);
  // reconstruct W_4 from cp[2] (0 replay steps).
  Unl::replay_from_cp(w, truths, cp, 2::usize, 4::usize, 4::usize, 2);
  Assert::equal(Unl::lane(w, 0::usize), Unl::lane(hist, 4::usize), "resume cp[2] + 0 steps = W_4 = 30");
  // reconstruct W_5 from cp[2] (1 replay step: apply sample 4).
  Unl::replay_from_cp(w, truths, cp, 2::usize, 4::usize, 5::usize, 2);
  Assert::equal(Unl::lane(w, 0::usize), Unl::lane(hist, 5::usize), "resume cp[2] + 1 step = W_5 = 31 (suffix bit-exact)");
  // reconstruct W_6 from cp[3] (0 replay steps).
  Unl::replay_from_cp(w, truths, cp, 3::usize, 6::usize, 6::usize, 2);
  Assert::equal(Unl::lane(w, 0::usize), Unl::lane(hist, 6::usize), "resume cp[3] + 0 steps = W_6 = 64");
  Alloc::os_release(region);
}

// THE CROWN (UNL-1/2/3): train the original + the from-scratch ground truth, then
// UNLEARN u by checkpoint-resumed replay. The unlearned weight BIT-EQUALS the
// from-scratch-without-u weight (exact unlearning), the influence delta is the
// nonzero 8, and the cost is the closed-form 3 (= N−p−1) vs 7 (= N−1).
test fn unlearn_equals_from_scratch_bit_identity() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let truths = Alloc::slice(region, 0::usize, 64::usize);
  let w = Alloc::slice(region, 64::usize, 8::usize);
  let hist = Alloc::slice(region, 72::usize, 72::usize);
  let cp = Alloc::slice(region, 144::usize, 40::usize);
  let stats = Alloc::slice(region, 184::usize, 16::usize);
  let fs_hist = Alloc::slice(region, 200::usize, 72::usize);
  let fs_cp = Alloc::slice(region, 272::usize, 40::usize);
  let fs_stats = Alloc::slice(region, 312::usize, 16::usize);
  let ul_out = Alloc::slice(region, 328::usize, 24::usize);
  Unl::load_dataset(truths);
  Unl::run_schedule(w, hist, cp, stats, truths, 8::usize, 8::usize, 2, 1::usize, 4::usize);
  Unl::run_schedule(w, fs_hist, fs_cp, fs_stats, truths, 5::usize, 8::usize, 2, 1::usize, 4::usize);
  Unl::unlearn(w, truths, cp, ul_out, 5::usize, 1::usize, 8::usize, 2);
  Assert::equal(Unl::lane(ul_out, 0::usize), Unl::lane(fs_stats, 0::usize), "UNL-1: unlearned == from-scratch-without-u, to the bit");
  Assert::equal(Unl::lane(ul_out, 0::usize), 32, "the unlearned weight is the clean optimum 32");
  Assert::equal(Unl::influence(Unl::lane(stats, 0::usize), Unl::lane(ul_out, 0::usize)), 8, "UNL-2: influence delta = 40 − 32 = 8 (nonzero)");
  Assert::equal(Unl::lane(ul_out, 1::usize), 3, "UNL-3: unlearn applied N−p−1 = 3 updates");
  Assert::equal(Unl::lane(fs_stats, 1::usize), 7, "UNL-3: from-scratch applied N−1 = 7 updates");
  Assert::equal(Unl::lane(ul_out, 2::usize), 4, "UNL-3: resumed from checkpoint step p = 4");
  Alloc::os_release(region);
}

// BIS-3 (checkpoint-spaced bisection): with checkpoints live, bisect the influence
// ONSET reconstructing each midpoint from the nearest checkpoint. Lands on u+1 = 6
// in ⌈log2 8⌉ = 3 replays with total replay steps 1 — vs Bis's from-STEP-0 total of
// 15. The checkpoint spacing cut the replay cost from 15 to 1.
test fn checkpoint_spaced_bisection() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let truths = Alloc::slice(region, 0::usize, 64::usize);
  let w = Alloc::slice(region, 64::usize, 8::usize);
  let hist = Alloc::slice(region, 72::usize, 72::usize);
  let cp = Alloc::slice(region, 144::usize, 40::usize);
  let stats = Alloc::slice(region, 184::usize, 16::usize);
  let fs_hist = Alloc::slice(region, 200::usize, 72::usize);
  let fs_cp = Alloc::slice(region, 272::usize, 40::usize);
  let fs_stats = Alloc::slice(region, 312::usize, 16::usize);
  let bis_out = Alloc::slice(region, 328::usize, 24::usize);
  Unl::load_dataset(truths);
  Unl::run_schedule(w, hist, cp, stats, truths, 8::usize, 8::usize, 2, 1::usize, 4::usize);
  Unl::run_schedule(w, fs_hist, fs_cp, fs_stats, truths, 5::usize, 8::usize, 2, 1::usize, 4::usize);
  Unl::bisect_cp(fs_hist, w, truths, cp, bis_out, 8::usize, 2, 1::usize);
  Assert::equal(Unl::lane(bis_out, 0::usize), 6, "BIS-3: influence onset found at u+1 = 6");
  Assert::equal(Unl::lane(bis_out, 1::usize), 3, "BIS-3: replays == ⌈log2 8⌉ = 3");
  Assert::equal(Unl::lane(bis_out, 2::usize), 1, "BIS-3: total replay steps == 1 (checkpoint-spaced, vs from-zero 15)");
  Alloc::os_release(region);
}

// Determinism of the whole procedure: run the unlearn pipeline TWICE in-process
// over freshly-trained checkpoints — the outcome words (final / applied / resume)
// are bit-identical. The unlearning procedure is itself a deterministic artifact.
test fn unlearn_is_deterministic() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let truths = Alloc::slice(region, 0::usize, 64::usize);
  let w = Alloc::slice(region, 64::usize, 8::usize);
  let hist = Alloc::slice(region, 72::usize, 72::usize);
  let cp = Alloc::slice(region, 144::usize, 40::usize);
  let stats = Alloc::slice(region, 184::usize, 16::usize);
  let out1 = Alloc::slice(region, 328::usize, 24::usize);
  let out2 = Alloc::slice(region, 352::usize, 24::usize);
  Unl::load_dataset(truths);
  Unl::run_schedule(w, hist, cp, stats, truths, 8::usize, 8::usize, 2, 1::usize, 4::usize);
  Unl::unlearn(w, truths, cp, out1, 5::usize, 1::usize, 8::usize, 2);
  Unl::unlearn(w, truths, cp, out2, 5::usize, 1::usize, 8::usize, 2);
  Assert::equal(Unl::lane(out2, 0::usize), Unl::lane(out1, 0::usize), "final weight identical across two in-process runs");
  Assert::equal(Unl::lane(out2, 1::usize), Unl::lane(out1, 1::usize), "applied count identical");
  Assert::equal(Unl::lane(out2, 2::usize), Unl::lane(out1, 2::usize), "resume step identical — the procedure is deterministic");
  Alloc::os_release(region);
}
