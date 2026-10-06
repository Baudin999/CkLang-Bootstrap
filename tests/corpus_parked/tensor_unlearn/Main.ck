// tensor_unlearn — "exact unlearning by replay" (plan_ai.md §2, C3 — the
// headline). "Remove this sample and PROVE the model no longer contains its
// influence" is open research in float-land (influence is untraceable through
// rounding-order variance); on a bit-deterministic substrate unlearning IS
// retraining-without-the-sample, made affordable by CHECKPOINTS and made PROVABLE
// by bit-comparison — and the removed sample's influence is itself a deterministic
// artifact (the bit-diff). Pure CkLang over `Tensor.ck`'s scalar cores + the ONE
// new reusable piece (the checkpoint idiom) — NO `/`, NO exp, NO float, NOTHING
// added to the floor or to `Tensor.ck`. The full hand tables (the schedule, the
// checkpoints, the unlearn replay, the from-scratch ground truth, the influence
// delta, the cost arithmetic, the BIS-3 walk, the results byte layout) live in
// Unl.ckh. In one breath:
//
//   SCHEDULE   one weight W, N=8, x=1, lr=shift 2, dataset T=[32,32,32,32,32,96,32,32].
//              Sample u=5 is the OUTLIER (truth 96). ORIGINAL curve
//              W = [0,16,24,28,30,31,64,48,40] (final 40); checkpoints every K=2:
//              cp = [0,24,30,64] (= W_0,W_2,W_4,W_6).
//   UNLEARN    resume cp[⌊u/K⌋] = cp[2] = W_4 = 30 (step p=(5>>1)<<1=4, strictly
//              before u), replay 4,5,6,7 with u skipped → final 32, applied 3.
//   GROUND     from-scratch full schedule with u skipped → final 32 (BIT-EQUAL to
//   TRUTH      the unlearned weight — UNL-1), applied 7.
//   INFLUENCE  40 − 32 = 8 (nonzero — the sample mattered; unlearn removed it).
//   BIS-3      checkpoint-spaced bisection of the influence onset lands on u+1=6
//              in 3 replays, total replay steps 1 (vs Bis's from-zero 15).
//
// THE CLAIMS (exit 42 iff all hold; 10..23 name the FIRST failure):
//   UNL-1 exact unlearning — unlearned final == from-scratch-without-u final, to
//         the bit (both 32); exact because cp[2] lies before u (prefix identical
//         by DV). UNL-2 influence delta 8 emitted (nonzero — non-vacuity). UNL-3
//         cost closed-form — unlearn 3 = N−p−1, from-scratch 7 = N−1. BIS-3
//         checkpoint-spaced bisection — onset 6, 3 replays, 1 replay step. DV —
//         the pipeline is deterministic across two in-process runs.
//
// THE NATIVE TESTS live in Probes.ck (pure index/step/fold arithmetic + the
// memory kernels, all green). Emits unlearn.results (17 deterministic words; the
// per-emit fd discipline) — every word hand-derivable, so the runner byte-compares
// the WHOLE file across separate invocations.

mod Main

fn main() -> Int {
  let region = Alloc::os_acquire(65536::usize);
  // ── The dataset (8 truths) — the schedule a sample is removed from. ──
  let truths = Alloc::slice(region, 0::usize, 64::usize);
  // ── The single weight scratch (re-seeded per run/replay). ──
  let w = Alloc::slice(region, 64::usize, 8::usize);
  // ── ORIGINAL run: full trajectory witness (9 lanes) + sparse checkpoints
  //    (ncp+1 = 5 lanes, lane 4 the dump) + stats {final, applied}. ──
  let hist = Alloc::slice(region, 72::usize, 72::usize);
  let cp = Alloc::slice(region, 144::usize, 40::usize);
  let stats = Alloc::slice(region, 184::usize, 16::usize);
  // ── FROM-SCRATCH (ground truth) run: its own history (the BIS-3 reference) +
  //    a throwaway cp + stats. ──
  let fs_hist = Alloc::slice(region, 200::usize, 72::usize);
  let fs_cp = Alloc::slice(region, 272::usize, 40::usize);
  let fs_stats = Alloc::slice(region, 312::usize, 16::usize);
  // ── UNLEARN outputs: two runs (determinism) of {final, applied, resume_step}. ──
  let ul_out = Alloc::slice(region, 328::usize, 24::usize);
  let ul_out2 = Alloc::slice(region, 352::usize, 24::usize);
  // ── BIS-3 output: {first-diff, replays, replay steps}. ──
  let bis_out = Alloc::slice(region, 376::usize, 24::usize);
  // ── The results slice (17 words = 136 bytes). ──
  let results = Alloc::slice(region, 400::usize, 160::usize);

  Unl::load_dataset(truths);

  // ═══ TRAIN both schedules. ═══
  // ORIGINAL (WITH u): skip_idx = N = 8 (out of range) ⇒ intact; checkpoints kept.
  Unl::run_schedule(w, hist, cp, stats, truths, 8::usize, 8::usize, 2, 1::usize, 4::usize);
  // FROM-SCRATCH (WITHOUT u): skip_idx = u = 5 ⇒ the ground truth.
  Unl::run_schedule(w, fs_hist, fs_cp, fs_stats, truths, 5::usize, 8::usize, 2, 1::usize, 4::usize);

  // ═══ UNLEARN twice (UNL-1/2/3 + determinism). ═══
  Unl::unlearn(w, truths, cp, ul_out, 5::usize, 1::usize, 8::usize, 2);
  Unl::unlearn(w, truths, cp, ul_out2, 5::usize, 1::usize, 8::usize, 2);

  // ═══ BIS-3: checkpoint-spaced bisection of the influence onset. ═══
  Unl::bisect_cp(fs_hist, w, truths, cp, bis_out, 8::usize, 2, 1::usize);

  // ── Witnesses (read into locals — the Fed law, before release). ──
  let orig_final = Unl::lane(stats, 0::usize);    // 40
  let fs_final = Unl::lane(fs_stats, 0::usize);    // 32
  let fs_applied = Unl::lane(fs_stats, 1::usize);  // 7
  let ul_final = Unl::lane(ul_out, 0::usize);      // 32
  let ul_applied = Unl::lane(ul_out, 1::usize);    // 3
  let ul_resume = Unl::lane(ul_out, 2::usize);     // 4
  let ul_final2 = Unl::lane(ul_out2, 0::usize);    // 32 (determinism replica)
  let cp0 = Unl::lane(cp, 0::usize);   // 0
  let cp1 = Unl::lane(cp, 1::usize);   // 24
  let cp2 = Unl::lane(cp, 2::usize);   // 30 (resumed from)
  let cp3 = Unl::lane(cp, 3::usize);   // 64
  let delta = Unl::influence(orig_final, ul_final);   // 8
  let b_onset = Unl::lane(bis_out, 0::usize);    // 6
  let b_replays = Unl::lane(bis_out, 1::usize);  // 3
  let b_rsteps = Unl::lane(bis_out, 2::usize);   // 1

  // ── Emit unlearn.results (17 deterministic words). ──
  Unl::put(results, 0::usize, orig_final);   Unl::put(results, 1::usize, ul_final);
  Unl::put(results, 2::usize, fs_final);     Unl::put(results, 3::usize, delta);
  Unl::put(results, 4::usize, 5);            Unl::put(results, 5::usize, 2);
  Unl::put(results, 6::usize, ul_resume);    Unl::put(results, 7::usize, ul_applied);
  Unl::put(results, 8::usize, fs_applied);   Unl::put(results, 9::usize, 8);
  Unl::put(results, 10::usize, cp0);         Unl::put(results, 11::usize, cp1);
  Unl::put(results, 12::usize, cp2);         Unl::put(results, 13::usize, cp3);
  Unl::put(results, 14::usize, b_onset);     Unl::put(results, 15::usize, b_rsteps);
  Unl::put(results, 16::usize, b_replays);
  let fd = Floor::openat(-100, "unlearn.results\0"::String, 577, 420);
  Floor::write_bytes(fd, results, 136);
  Floor::close(fd);

  Alloc::os_release(region);

  // ── The verdict fold — first failing check names itself (10..23), else 42. ──
  //   UNL-1 · exact unlearning.
  let v0 = Unl::bad(fs_final, 32, 10);                    // ground truth learned the clean optimum
  let v1 = Unl::first(v0, Unl::bad(orig_final, 40, 11));  // original (WITH u) final — the influence baseline
  let v2 = Unl::first(v1, Unl::bad(cp2, 30, 12));         // the resumed checkpoint cp[2] = W_4 (strictly before u)
  let v3 = Unl::first(v2, Unl::bad(ul_final, fs_final, 13)); // UNL-1: unlearned BIT-EQUALS from-scratch (to the bit)
  let v4 = Unl::first(v3, Unl::bad(ul_final, 32, 14));    // pins the hand-derived value
  //   UNL-2 · the influence delta.
  let v5 = Unl::first(v4, Unl::bad(delta, 8, 15));        // influence = 40 − 32 = 8
  let v6 = Unl::first(v5, Unl::bad_ne(orig_final, ul_final, 16)); // nonzero: the models genuinely differed (non-vacuity)
  //   UNL-3 · cost in closed form.
  let v7 = Unl::first(v6, Unl::bad(ul_applied, 3, 17));   // unlearn applied N−p−1 = 3
  let v8 = Unl::first(v7, Unl::bad(fs_applied, 7, 18));   // from-scratch applied N−1 = 7
  let v9 = Unl::first(v8, Unl::bad(ul_resume, 4, 19));    // resume step p = (u>>1)<<1 = 4
  //   DV · determinism of the whole procedure.
  let v10 = Unl::first(v9, Unl::bad(ul_final2, ul_final, 20)); // replica 2 == replica 1
  //   BIS-3 · checkpoint-spaced bisection.
  let v11 = Unl::first(v10, Unl::bad(b_onset, 6, 21));    // influence onset = u+1 = 6
  let v12 = Unl::first(v11, Unl::bad(b_rsteps, 1, 22));   // total replay steps = 1 (closed-form, ≪ 15)
  let verdict = Unl::first(v12, Unl::bad(b_replays, 3, 23)); // replays = ⌈log2 N⌉ = 3
  match verdict == 0 {
    true  -> 42
    false -> verdict
  }
}
