// tensor_bisect — the "bisectable training run" stone (plan_ai.md §2, C2). On a
// bit-deterministic substrate, a bad behavior in a trained model is traced to THE
// EXACT STEP AND SAMPLE that introduced it: divergence is a bit-EVENT, replay is
// EXACT (same init + same samples ⇒ same words — DV), so a binary search over
// training PREFIXES finds the culprit in ⌈log2 N⌉ replays. Float training cannot
// do this at all; here the whole apparatus is a while-loop and a comparator, pure
// CkLang over `Tensor.ck`'s scalar cores — NO `/`, NO exp, NO float, NOTHING added
// to the floor or to `Tensor.ck` (bisect is REUSE of the training recipe). The full
// hand tables (both trajectories, the divergence point, the bisection walk, the
// results byte layout) live in Bis.ckh. In one breath:
//
//   SCHEDULE  one weight W, N=8 samples all (x=1, truth=32), lr=shift 2 → the
//             canonical tensor_train curve W = [0,16,24,28,30,31,32,32,32].
//   CORRUPT   sample c=5 mislabelled truth'=0 → W' first differs at index c+1=6
//             (32 vs 16) and PERSISTS to the end (final 32 vs 28 — bad behavior).
//   BISECT    replay-to-midpoint + bit-compare vs the recorded clean history →
//             lands on c=5 in 3 = ⌈log2 8⌉ replays, 15 total replayed steps.
//
// THE CLAIMS (exit 42 iff all hold; 10..19 name the FIRST failure):
//   BIS-1 divergence is a bit-event — histories bit-equal through step c, FIRST
//         differ at exactly c+1, a scan finds that index, divergence persists.
//   BIS-2 bisection finds the culprit — the CkLang loop lands on c, replay count ==
//         ⌈log2 N⌉, total replayed steps == the closed-form 15, procedure
//         deterministic (run twice in-process, identical outcome words).
//   BIS-3 DEFERRED — bisection over checkpoint spacing (rides C3), NOT built here.
//
// THE NATIVE TESTS live in Probes.ck (pure index/step/scan arithmetic + the memory
// kernels, all green). Emits bisect.results (12 deterministic words; the per-emit
// fd discipline, the Meta.ck shape) — every word hand-derivable, so the runner
// byte-compares the WHOLE file across separate invocations.

mod Main

fn main() -> Int {
  let region = Alloc::os_acquire(65536::usize);
  // ── The two recorded trajectories (N+1 = 9 lanes each — the full history,
  //    NOT the C3 checkpoint idiom). Two independent region lanes, same init. ──
  let clean_hist = Alloc::slice(region, 0::usize, 72::usize);
  let corr_hist  = Alloc::slice(region, 72::usize, 72::usize);
  // ── The single weight (re-seeded per run/replay) and a replay scratch. ──
  let w       = Alloc::slice(region, 144::usize, 8::usize);
  let scratch = Alloc::slice(region, 152::usize, 72::usize);
  // ── Bisection outputs: two runs (determinism) of {culprit, replays, steps}. ──
  let out1 = Alloc::slice(region, 224::usize, 24::usize);
  let out2 = Alloc::slice(region, 248::usize, 24::usize);
  // ── The results slice. ──
  let results = Alloc::slice(region, 272::usize, 96::usize);

  // ═══ RUN BOTH SCHEDULES (BIS-1: record the two full histories). ═══
  // Clean: corrupt_idx = 8 (= N, never hit) ⇒ no corruption.
  Bis::run_schedule(w, clean_hist, 32, 8::usize, 0, 8::usize, 2);
  // Corrupted: sample c = 5 mislabelled truth' = 0.
  Bis::run_schedule(w, corr_hist, 32, 5::usize, 0, 8::usize, 2);

  // ── History witnesses (read into locals — the Fed law, before release). ──
  let clean4 = Bis::lane(clean_hist, 4::usize);   // 30
  let corr4  = Bis::lane(corr_hist, 4::usize);    // 30 (shared prefix)
  let clean5 = Bis::lane(clean_hist, 5::usize);   // 31
  let corr5  = Bis::lane(corr_hist, 5::usize);    // 31 (bit-equal AT c)
  let clean6 = Bis::lane(clean_hist, 6::usize);   // 32
  let corr6  = Bis::lane(corr_hist, 6::usize);    // 16 (FIRST divergence, c+1)
  let clean_final = Bis::lane(clean_hist, 8::usize);  // 32
  let corr_final  = Bis::lane(corr_hist, 8::usize);   // 28 (persists — bad behavior)

  // ── The divergence SCAN — first differing lane (sentinel = N+1 = 9). ──
  let div_idx = Bis::scan_diff(clean_hist, corr_hist, 9::usize, 9::usize);  // 6
  let div_word = div_idx::Int;

  // ═══ BISECT twice (BIS-2: culprit + replay count + steps + determinism). ═══
  Bis::bisect(clean_hist, w, scratch, out1, 32, 5::usize, 0, 2, 8::usize);
  Bis::bisect(clean_hist, w, scratch, out2, 32, 5::usize, 0, 2, 8::usize);
  let c1 = Bis::lane(out1, 0::usize);      // 5  (culprit)
  let rep1 = Bis::lane(out1, 1::usize);    // 3  (replays == ceil(log2 8))
  let steps1 = Bis::lane(out1, 2::usize);  // 15 (total replayed steps)
  let c2 = Bis::lane(out2, 0::usize);      // 5  (replica)
  let rep2 = Bis::lane(out2, 1::usize);    // 3
  let steps2 = Bis::lane(out2, 2::usize);  // 15

  // ── The determinism fold: replica 2 word-for-word equals replica 1. ──
  let det = Bis::first(Bis::bad(c2, c1, 19), Bis::first(Bis::bad(rep2, rep1, 19), Bis::bad(steps2, steps1, 19)));

  // ── Emit bisect.results (12 deterministic words). ──
  Bis::put(results, 0::usize, div_word);   Bis::put(results, 1::usize, c1);
  Bis::put(results, 2::usize, rep1);       Bis::put(results, 3::usize, steps1);
  Bis::put(results, 4::usize, clean_final); Bis::put(results, 5::usize, corr_final);
  Bis::put(results, 6::usize, clean5);     Bis::put(results, 7::usize, corr5);
  Bis::put(results, 8::usize, clean6);     Bis::put(results, 9::usize, corr6);
  Bis::put(results, 10::usize, 8);         Bis::put(results, 11::usize, 3);
  let fd = Floor::openat(-100, "bisect.results\0"::String, 577, 420);
  Floor::write_bytes(fd, results, 96);
  Floor::close(fd);

  Alloc::os_release(region);

  // ── The verdict fold — first failing check names itself (10..19), else 42. ──
  //   BIS-1 · divergence is a bit-event.
  let v0 = Bis::bad(clean_final, 32, 10);                 // clean run is the canonical curve (W=32)
  let v1 = Bis::first(v0, Bis::bad(clean4, corr4, 11));   // shared prefix bit-equal before c (index 4)
  let v2 = Bis::first(v1, Bis::bad(clean5, corr5, 12));   // bit-equal AT step c (index 5 = last agreement)
  let v3 = Bis::first(v2, Bis::bad_ne(clean6, corr6, 13)); // FIRST divergence at index c+1 (32 != 16)
  let v4 = Bis::first(v3, Bis::bad(div_idx::Int, 6, 14));  // the scan found the divergence at exactly c+1 = 6
  let v5 = Bis::first(v4, Bis::bad_ne(clean_final, corr_final, 15)); // divergence PERSISTS (32 != 28 — bad behavior)
  //   BIS-2 · bisection finds the culprit.
  let v6 = Bis::first(v5, Bis::bad(c1, 5, 16));           // the loop LANDS on the culprit c = 5
  let v7 = Bis::first(v6, Bis::bad(rep1, 3, 17));         // replay count == ceil(log2 N) = 3
  let v8 = Bis::first(v7, Bis::bad(steps1, 15, 18));      // total replayed steps == closed-form 15
  let verdict = Bis::first(v8, det);                       // determinism: replica 2 == replica 1
  match verdict == 0 {
    true  -> 42
    false -> verdict
  }
}
