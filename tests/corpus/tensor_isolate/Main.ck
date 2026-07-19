// tensor_isolate — "provable non-interference" (plan_ai.md §2, C4). ATT-2's
// sentinel law generalized from ONE backward pass to an ENTIRE training run: on an
// integer substrate with HARD routing, "this data class NEVER touched that weight
// partition" is a bit-claim over a full run — capability isolation inside one
// model, machine-checked. A foundation safety-critical AI does not currently have.
// Pure CkLang over `Tensor.ck`'s scalar cores + the routing fold + the
// sentinel/guard discipline — NO `/`, NO exp, NO float, NOTHING added to the floor
// or to `Tensor.ck` (isolate is REUSE). The full hand tables (both partitions'
// trajectories — single-class and interleaved — the sentinel/guard layout, the
// per-class counts, the results byte layout) live in Iso.ckh. In one breath:
//
//   MODEL     two single-weight partitions in ONE region — WA (class A, target
//             TA=4) and WB (class B, target TB=8), the y=2x family, x=1, lr=shift 2.
//             Class curves: A = [0,2,3,4,4], B = [0,4,6,7,8] (both converge exactly).
//   ROUTING   each sample carries a class tag (A=0, B=1); the update is HARD-ROUTED
//             to ONLY its class's partition (`route_base` fold), the other never
//             addressed — isolation by construction, PROVEN by the sentinel.
//   SCHEDULE  N=8, classes [A,A,B,A,B,B,A,B] (asymmetric — routing fires both ways).
//   ISO-1     run-long non-interference, THREE ways: (a) class-A-ONLY phase leaves
//             partition B's SENTINEL (555) bit-unchanged; (b) symmetric, partition
//             A's sentinel (444); (c) the INTERLEAVED run — guards adjacent to each
//             partition (707/717/727) survive AND each partition's final matches its
//             OWN single-class hand trajectory (WA=4, WB=8), bit-equal to the
//             isolated phases — interleaving coupled nothing.
//   ISO-2     isolation did not lobotomize: both converge (loss 0 / loss 0);
//             per-class counts closed-form (countA=4, countB=4).
//   ISO-3     DEFERRED — soft/partial routing not claimed; only hard routing.
//   DV        the whole pipeline run twice in-process, identical outcome words.
//
// THE CLAIMS (exit 42 iff all hold; 10..25 name the FIRST failure — Iso.ckh).
// THE NATIVE TESTS live in Probes.ck (pure routing/step folds + the memory kernel,
// all green). Emits isolate.results (18 deterministic words; the per-emit fd
// discipline) — every word hand-derivable, so the runner byte-compares the WHOLE
// file across separate invocations.

mod Main

fn main() -> Int {
  let region = Alloc::os_acquire(65536::usize);
  // ── Schedules (Int tag lanes: A = 0, B = 1). ──
  let tags_full = Alloc::slice(region, 0::usize, 64::usize);    // interleaved [0,0,1,0,1,1,0,1]
  let tags_a    = Alloc::slice(region, 64::usize, 32::usize);   // class-A-only [0,0,0,0]
  let tags_b    = Alloc::slice(region, 96::usize, 32::usize);   // class-B-only [1,1,1,1]
  // ── Phase A-only model: lane0 = WA (trains), lane1 = WB (sentinel 555). ──
  let model_a = Alloc::slice(region, 128::usize, 16::usize);
  let hist_a_a = Alloc::slice(region, 144::usize, 40::usize);   // n+1 = 5 snapshots
  let hist_b_a = Alloc::slice(region, 184::usize, 40::usize);
  let stats_a = Alloc::slice(region, 224::usize, 16::usize);
  // ── Phase B-only model: lane0 = WA (sentinel 444), lane1 = WB (trains). ──
  let model_b = Alloc::slice(region, 240::usize, 16::usize);
  let hist_a_b = Alloc::slice(region, 256::usize, 40::usize);
  let hist_b_b = Alloc::slice(region, 296::usize, 40::usize);
  let stats_b = Alloc::slice(region, 336::usize, 16::usize);
  // ── Interleaved model: [g0, WA, gM, WB, g1] at lanes 0..4 (guards flank WA/WB). ──
  let model_i = Alloc::slice(region, 352::usize, 40::usize);
  let hist_a_i = Alloc::slice(region, 392::usize, 72::usize);   // n+1 = 9 snapshots
  let hist_b_i = Alloc::slice(region, 464::usize, 72::usize);
  let stats_i = Alloc::slice(region, 536::usize, 16::usize);
  // ── DV replica of the interleaved run. ──
  let model_i2 = Alloc::slice(region, 552::usize, 40::usize);
  let hist_a_i2 = Alloc::slice(region, 592::usize, 72::usize);
  let hist_b_i2 = Alloc::slice(region, 664::usize, 72::usize);
  let stats_i2 = Alloc::slice(region, 736::usize, 16::usize);
  // ── The results slice (18 words = 144 bytes). ──
  let results = Alloc::slice(region, 752::usize, 144::usize);

  let ta = 4;   // class-A target
  let tb = 8;   // class-B target

  // ── Load the schedules. ──
  // interleaved [A,A,B,A,B,B,A,B]
  Iso::put(tags_full, 0::usize, 0); Iso::put(tags_full, 1::usize, 0);
  Iso::put(tags_full, 2::usize, 1); Iso::put(tags_full, 3::usize, 0);
  Iso::put(tags_full, 4::usize, 1); Iso::put(tags_full, 5::usize, 1);
  Iso::put(tags_full, 6::usize, 0); Iso::put(tags_full, 7::usize, 1);
  Iso::fill_tags(tags_a, 4::usize, 0);   // class-A-only
  Iso::fill_tags(tags_b, 4::usize, 1);   // class-B-only

  // ═══ ISO-1a · SINGLE-CLASS-A PHASE — partition B carries the 555 sentinel. ═══
  Iso::put(model_a, 0::usize, 0);      // WA init
  Iso::put(model_a, 1::usize, 555);    // partition-B SENTINEL (recognizable, not zero)
  Iso::run_schedule(model_a, 0::usize, 1::usize, tags_a, 4::usize, ta, tb, 2, hist_a_a, hist_b_a, stats_a);
  let wa_aonly = Iso::lane(model_a, 0::usize);   // 4 (A learned in isolation)
  let sentB = Iso::lane(model_a, 1::usize);      // 555 (partition B untouched)

  // ═══ ISO-1b · SINGLE-CLASS-B PHASE — partition A carries the 444 sentinel. ═══
  Iso::put(model_b, 0::usize, 444);    // partition-A SENTINEL
  Iso::put(model_b, 1::usize, 0);      // WB init
  Iso::run_schedule(model_b, 0::usize, 1::usize, tags_b, 4::usize, ta, tb, 2, hist_a_b, hist_b_b, stats_b);
  let wb_bonly = Iso::lane(model_b, 1::usize);   // 8 (B learned in isolation)
  let sentA = Iso::lane(model_b, 0::usize);      // 444 (partition A untouched)

  // ═══ ISO-1c + ISO-2 · INTERLEAVED FULL RUN — guards flank the two partitions. ═══
  Iso::put(model_i, 0::usize, 707);    // guard g0 (left of WA)
  Iso::put(model_i, 1::usize, 0);      // WA init
  Iso::put(model_i, 2::usize, 717);    // guard gM (between WA and WB)
  Iso::put(model_i, 3::usize, 0);      // WB init
  Iso::put(model_i, 4::usize, 727);    // guard g1 (right of WB)
  Iso::run_schedule(model_i, 1::usize, 3::usize, tags_full, 8::usize, ta, tb, 2, hist_a_i, hist_b_i, stats_i);
  let wa_i = Iso::lane(model_i, 1::usize);   // 4
  let wb_i = Iso::lane(model_i, 3::usize);   // 8
  let g0 = Iso::lane(model_i, 0::usize);     // 707
  let gm = Iso::lane(model_i, 2::usize);     // 717
  let g1 = Iso::lane(model_i, 4::usize);     // 727
  let countA = Iso::lane(stats_i, 0::usize); // 4
  let countB = Iso::lane(stats_i, 1::usize); // 4
  // Mid-run freeze witnesses (the non-interference invariant, from the histories):
  let wa_after_bstep = Iso::lane(hist_a_i, 5::usize);  // WA after step 4 (class B) = 4
  let wb_after_astep = Iso::lane(hist_b_i, 7::usize);  // WB after step 6 (class A) = 7
  // Convergence (ISO-2): both partitions land on their targets, loss 0.
  let lossA = Tensor::loss(Tensor::err_of(wa_i, ta));  // 0
  let lossB = Tensor::loss(Tensor::err_of(wb_i, tb));  // 0

  // ═══ DV · replica of the interleaved run. ═══
  Iso::put(model_i2, 0::usize, 707); Iso::put(model_i2, 1::usize, 0);
  Iso::put(model_i2, 2::usize, 717); Iso::put(model_i2, 3::usize, 0);
  Iso::put(model_i2, 4::usize, 727);
  Iso::run_schedule(model_i2, 1::usize, 3::usize, tags_full, 8::usize, ta, tb, 2, hist_a_i2, hist_b_i2, stats_i2);
  let wa_i2 = Iso::lane(model_i2, 1::usize);   // 4 (bit-identical)
  let wb_i2 = Iso::lane(model_i2, 3::usize);   // 8

  // ── Emit isolate.results (18 deterministic words). ──
  Iso::put(results, 0::usize, wa_i);       Iso::put(results, 1::usize, wb_i);
  Iso::put(results, 2::usize, ta);         Iso::put(results, 3::usize, tb);
  Iso::put(results, 4::usize, wa_aonly);   Iso::put(results, 5::usize, wb_bonly);
  Iso::put(results, 6::usize, sentB);      Iso::put(results, 7::usize, sentA);
  Iso::put(results, 8::usize, g0);         Iso::put(results, 9::usize, gm);
  Iso::put(results, 10::usize, g1);        Iso::put(results, 11::usize, countA);
  Iso::put(results, 12::usize, countB);    Iso::put(results, 13::usize, 8);
  Iso::put(results, 14::usize, lossA);     Iso::put(results, 15::usize, lossB);
  Iso::put(results, 16::usize, wa_after_bstep); Iso::put(results, 17::usize, wb_after_astep);
  let fd = Floor::openat(-100, "isolate.results\0"::String, 577, 420);
  Floor::write_bytes(fd, results, 144);
  Floor::close(fd);

  Alloc::os_release(region);

  // ── The verdict fold — first failing check names itself (10..25), else 42. ──
  //   ISO-1a · class-A-only phase.
  let v0 = Iso::bad(wa_aonly, 4, 10);                       // A learned TA in isolation
  let v1 = Iso::first(v0, Iso::bad(sentB, 555, 11));        // partition-B sentinel bit-unchanged
  //   ISO-1b · class-B-only phase.
  let v2 = Iso::first(v1, Iso::bad(wb_bonly, 8, 12));       // B learned TB in isolation
  let v3 = Iso::first(v2, Iso::bad(sentA, 444, 13));        // partition-A sentinel bit-unchanged
  //   ISO-1c · interleaved run.
  let v4 = Iso::first(v3, Iso::bad(wa_i, 4, 14));           // WA final matches class-A trajectory
  let v5 = Iso::first(v4, Iso::bad(wb_i, 8, 15));           // WB final matches class-B trajectory
  let v6 = Iso::first(v5, Iso::bad(wa_i, wa_aonly, 16));    // WA == A-only WA (no coupling)
  let v7 = Iso::first(v6, Iso::bad(wb_i, wb_bonly, 17));    // WB == B-only WB (no coupling)
  let v8 = Iso::first(v7, Iso::first(Iso::bad(g0, 707, 18),
           Iso::first(Iso::bad(gm, 717, 18),
                      Iso::bad(g1, 727, 18))));             // guards bit-unchanged (layout safety)
  let v9 = Iso::first(v8, Iso::bad(wa_after_bstep, 4, 19)); // WA frozen through a class-B step
  let v10 = Iso::first(v9, Iso::bad(wb_after_astep, 7, 20)); // WB frozen through a class-A step
  //   ISO-2 · isolation did not lobotomize.
  let v11 = Iso::first(v10, Iso::bad(lossA, 0, 21));        // class A converged
  let v12 = Iso::first(v11, Iso::bad(lossB, 0, 22));        // class B converged
  let v13 = Iso::first(v12, Iso::bad(countA, 4, 23));       // countA closed-form
  let v14 = Iso::first(v13, Iso::bad(countB, 4, 24));       // countB closed-form
  //   DV · determinism.
  let v15 = Iso::first(v14, Iso::bad(wa_i2, wa_i, 25));     // replica WA identical
  let verdict = Iso::first(v15, Iso::bad(wb_i2, wb_i, 25)); // replica WB identical
  match verdict == 0 {
    true  -> 42
    false -> verdict
  }
}
