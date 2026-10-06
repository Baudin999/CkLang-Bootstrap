// tensor_fedv2 — VERIFIABLE FEDERATION (plan_ai.md §2, C5 — the LAST capability
// stair). In float-land a malicious/faulty shard is caught MAYBE, by statistical
// outlier-trimming; on a bit-deterministic substrate every shard's contribution is
// CHECKABLE — an honest shard's submitted weights bit-EQUAL a replay of its declared
// work, a corrupted shard's submission FAILS its replay check and is excluded by
// PROOF, not suspicion. Byzantine robustness by verification. This EXTENDS
// `tensor_fed`: the honest, VERIFIED subset here IS a tensor_fed federation, and it
// SURVIVES two Byzantine members with ZERO statistical machinery. Pure CkLang over
// `Tensor.ck`'s scalar cores + the merge law + the replay/bit-compare/verdict
// discipline — NO `/`, NO exp, NO float, NO new kernel, NO floor change, NOTHING
// added to `Tensor.ck` (fedv2 is REUSE). The full hand tables (all four shard
// trajectories, both corruptions + why each fails, the verified vs naive merges, the
// post-merge convergence, the replay costs, the results byte layout) live in Fv2.ckh.
// In one breath:
//
//   FEDERATION  K = 4 shards, y=2x family, shared init W = 0, lr = shift 4 (stable
//               for x ∈ {1,2,3}). shard 0 (x=1,t=32,1)→4 · shard 1 (x=3,t=96,1)→36
//               (both HONEST); shard 2 (x=2,t=64,2, true 24) and shard 3 (x=1,t=32,
//               declares 1) are BYZANTINE.
//   CORRUPTION  shard 2 WRONG WEIGHTS — submits 24+4 = 28 (in [4,36]); shard 3 STEPS
//               LIE — submits its true 2-step final 8 but declares 1 step (replay
//               → 4). Both corrupt values sit INSIDE the honest range [4,36], so
//               outlier-trimming could not flag them; in fact the honest 4/36 are the
//               EXTREMES and the Byzantine 8/28 the INTERIOR — statistics would trim
//               the honest shards and keep the corrupted ones.
//   VERIFY      the coordinator REPLAYS each shard's declared work and bit-compares:
//               verdict [1,1,0,0]. Verified count = 2 (a power of two). VERIFIED
//               merge = verdict-masked (Σ verd·sub)>>1 = 40>>1 = 20 (the tensor_fed
//               law over the two honest). NAIVE merge over ALL four = 76>>2 = 19 ≠ 20.
//   SURVIVE     post-merge union training from 20 converges 20→28→31→32, total loss 0
//               — the federation survived two Byzantine shards by proof, not statistics.
//   DV          the whole pipeline run twice in-process, identical words.
//   FED-3 residue (DEFERRED): multi-PROCESS / cross-MACHINE shards + coordinator
//               TRUST. The verification LAW is what is proven, and it is
//               process-shape-independent by DV.
//
// THE CLAIMS (exit 42 iff all hold; 10..31 the FED-4/5/DV failures, 32..37 the FED-6
// statistical-defense negative controls — Fv2.ckh). THE NATIVE TESTS live in
// Probes.ck (pure verdict/merge/step/sort folds + the memory kernel, all green).
// Emits fedv2.results (34 deterministic words; the per-emit fd
// discipline) — every word hand-derivable, so the runner byte-compares the WHOLE file
// across separate invocations.

mod Main

fn main() -> Int {
  let region = Alloc::os_acquire(65536::usize);
  // ── Federation output slices (4 lanes = 32 B each; agg 6 lanes = 48 B). ──
  let sub = Alloc::slice(region, 0::usize, 32::usize);
  let rep = Alloc::slice(region, 32::usize, 32::usize);
  let verd = Alloc::slice(region, 64::usize, 32::usize);
  let agg = Alloc::slice(region, 96::usize, 48::usize);
  // ── DV replica of the whole federation. ──
  let sub2 = Alloc::slice(region, 144::usize, 32::usize);
  let rep2 = Alloc::slice(region, 176::usize, 32::usize);
  let verd2 = Alloc::slice(region, 208::usize, 32::usize);
  let agg2 = Alloc::slice(region, 240::usize, 48::usize);
  // ── The results slice (34 words = 272 bytes; +10 FED-6 comparison-arm words). ──
  let results = Alloc::slice(region, 288::usize, 272::usize);

  // ═══ RUN the verifiable federation twice (the pipeline + DV). ═══
  Fv2::run_federation(sub, rep, verd, agg, 4);
  Fv2::run_federation(sub2, rep2, verd2, agg2, 4);

  // ── Read every witness into locals (the Fed law — read before release). ──
  let s0_sub = Fv2::lane(sub, 0::usize);   let s0_rep = Fv2::lane(rep, 0::usize);   let s0_v = Fv2::lane(verd, 0::usize);
  let s1_sub = Fv2::lane(sub, 1::usize);   let s1_rep = Fv2::lane(rep, 1::usize);   let s1_v = Fv2::lane(verd, 1::usize);
  let s2_sub = Fv2::lane(sub, 2::usize);   let s2_rep = Fv2::lane(rep, 2::usize);   let s2_v = Fv2::lane(verd, 2::usize);
  let s3_sub = Fv2::lane(sub, 3::usize);   let s3_rep = Fv2::lane(rep, 3::usize);   let s3_v = Fv2::lane(verd, 3::usize);
  let vcount = Fv2::lane(agg, 0::usize);   // 2
  let vmerge = Fv2::lane(agg, 1::usize);   // 20
  let nmerge = Fv2::lane(agg, 2::usize);   // 19
  let post_w = Fv2::lane(agg, 3::usize);   // 32
  let ploss = Fv2::lane(agg, 4::usize);    // 0
  let rsteps = Fv2::lane(agg, 5::usize);   // 5
  // DV replica outcome words.
  let s0_sub2 = Fv2::lane(sub2, 0::usize);
  let s2_sub2 = Fv2::lane(sub2, 2::usize);
  let vmerge2 = Fv2::lane(agg2, 1::usize);
  let nmerge2 = Fv2::lane(agg2, 2::usize);
  let post_w2 = Fv2::lane(agg2, 3::usize);

  // ── FED-6 · the statistical-defense comparison arms (pure negative controls). ──
  // Sort the four submissions, form the trimmed mean and median (both land on the
  // Byzantine interior pair), and cross-check trim acceptance against the replay
  // verdicts (accepted → Byzantine, rejected → honest). The first-step divergence:
  // one union step from the trimmed 18 (→ 27) vs from the verified 20 (→ 28).
  let srt0 = Fv2::sorted_0(s0_sub, s1_sub, s2_sub, s3_sub);   // 4
  let srt1 = Fv2::sorted_1(s0_sub, s1_sub, s2_sub, s3_sub);   // 8
  let srt2 = Fv2::sorted_2(s0_sub, s1_sub, s2_sub, s3_sub);   // 28
  let srt3 = Fv2::sorted_3(s0_sub, s1_sub, s2_sub, s3_sub);   // 36
  let trimmed = Fv2::trimmed_mean(s0_sub, s1_sub, s2_sub, s3_sub);   // 18
  let med = Fv2::median4(s0_sub, s1_sub, s2_sub, s3_sub);            // 18
  let trim_acc_v = Fv2::trim_accepted_vsum(s0_sub, s1_sub, s2_sub, s3_sub, s0_v, s1_v, s2_v, s3_v);   // 0
  let trim_rej_v = Fv2::trim_rejected_vsum(s0_sub, s1_sub, s2_sub, s3_sub, s0_v, s1_v, s2_v, s3_v);   // 2
  let step18 = Fv2::union_step(18, 1, 32, 3, 96, 5);   // 27 (one union step from the trimmed 18)
  let step20 = Fv2::union_step(20, 1, 32, 3, 96, 5);   // 28 (one union step from the verified 20)

  // ── Emit fedv2.results (34 deterministic words). ──
  Fv2::put(results, 0::usize, 1);        Fv2::put(results, 1::usize, s0_sub);   // shard 0
  Fv2::put(results, 2::usize, s0_rep);   Fv2::put(results, 3::usize, s0_v);
  Fv2::put(results, 4::usize, 1);        Fv2::put(results, 5::usize, s1_sub);   // shard 1
  Fv2::put(results, 6::usize, s1_rep);   Fv2::put(results, 7::usize, s1_v);
  Fv2::put(results, 8::usize, 2);        Fv2::put(results, 9::usize, s2_sub);   // shard 2
  Fv2::put(results, 10::usize, s2_rep);  Fv2::put(results, 11::usize, s2_v);
  Fv2::put(results, 12::usize, 1);       Fv2::put(results, 13::usize, s3_sub);  // shard 3
  Fv2::put(results, 14::usize, s3_rep);  Fv2::put(results, 15::usize, s3_v);
  Fv2::put(results, 16::usize, vcount);  Fv2::put(results, 17::usize, vmerge);  // aggregates
  Fv2::put(results, 18::usize, nmerge);  Fv2::put(results, 19::usize, post_w);
  Fv2::put(results, 20::usize, ploss);   Fv2::put(results, 21::usize, rsteps);
  Fv2::put(results, 22::usize, 4);       Fv2::put(results, 23::usize, 4);       // K · lr_shift
  Fv2::put(results, 24::usize, srt0);    Fv2::put(results, 25::usize, srt1);    // FED-6: sorted[0..3]
  Fv2::put(results, 26::usize, srt2);    Fv2::put(results, 27::usize, srt3);
  Fv2::put(results, 28::usize, trimmed); Fv2::put(results, 29::usize, med);     // trimmed mean · median
  Fv2::put(results, 30::usize, trim_acc_v); Fv2::put(results, 31::usize, trim_rej_v); // trim acc/rej verdict sums
  Fv2::put(results, 32::usize, step18);  Fv2::put(results, 33::usize, step20);  // step-1 from 18 · from 20
  let fd = Floor::openat(-100, "fedv2.results\0"::String, 577, 420);
  Floor::write_bytes(fd, results, 272);
  Floor::close(fd);

  Alloc::os_release(region);

  // ── The verdict fold — first failing check names itself (10..31), else 42. ──
  //   FED-4 · the replay-check law (honest shards verifiable).
  let v0 = Fv2::bad(s0_rep, 4, 10);                          // shard 0 replayed = 4
  let v1 = Fv2::first(v0, Fv2::bad(s0_sub, 4, 11));          // shard 0 submitted = 4
  let v2 = Fv2::first(v1, Fv2::bad(s0_v, 1, 12));            // FED-4: shard 0 PASS (submitted ≡ replayed)
  let v3 = Fv2::first(v2, Fv2::bad(s1_rep, 36, 13));         // shard 1 replayed = 36
  let v4 = Fv2::first(v3, Fv2::bad(s1_sub, 36, 14));         // shard 1 submitted = 36
  let v5 = Fv2::first(v4, Fv2::bad(s1_v, 1, 15));            // FED-4: shard 1 PASS
  let v6 = Fv2::first(v5, Fv2::differ(s0_sub, s1_sub, 16));  // the two honest submissions genuinely differ
  //   FED-5 · Byzantine detection by proof.
  let v7 = Fv2::first(v6, Fv2::bad(s2_rep, 24, 17));         // shard 2 replayed (declared 2-step) = 24
  let v8 = Fv2::first(v7, Fv2::bad(s2_sub, 28, 18));         // shard 2 submitted (corrupt, in-range) = 28
  let v9 = Fv2::first(v8, Fv2::bad(s2_v, 0, 19));            // FED-5: shard 2 FAIL (wrong weights caught)
  let v10 = Fv2::first(v9, Fv2::bad(s3_rep, 4, 20));         // shard 3 replayed (declared 1-step) = 4
  let v11 = Fv2::first(v10, Fv2::bad(s3_sub, 8, 21));        // shard 3 submitted (steps-lie, in-range) = 8
  let v12 = Fv2::first(v11, Fv2::bad(s3_v, 0, 22));          // FED-5: shard 3 FAIL (steps-lie caught)
  //   FED-5 · the verified merge, the negative control, the survival.
  let v13 = Fv2::first(v12, Fv2::bad(vcount, 2, 23));        // verified count = 2 (a power of two)
  let v14 = Fv2::first(v13, Fv2::bad(vmerge, 20, 24));       // verified merge (Σ verd·sub)>>1 = 20
  let v15 = Fv2::first(v14, Fv2::differ(vmerge, 32, 25));    // the verified merge is pre-convergence (!= 32)
  let v16 = Fv2::first(v15, Fv2::bad(nmerge, 19, 26));       // naive merge over ALL four = 19
  let v17 = Fv2::first(v16, Fv2::differ(nmerge, vmerge, 27)); // FED-5: naive != verified (statistics-risk witness)
  let v18 = Fv2::first(v17, Fv2::bad(post_w, 32, 28));       // FED-5: post-merge converges to 32 (survived)
  let v19 = Fv2::first(v18, Fv2::bad(ploss, 0, 29));         // post-merge total loss = 0
  let v20 = Fv2::first(v19, Fv2::bad(rsteps, 5, 30));        // CCR: total replay steps = 5 (closed form)
  //   DV · determinism of the whole verifiable pipeline.
  let v21 = Fv2::first(v20, Fv2::bad(s0_sub2, s0_sub, 31));  // replica: honest submission identical
  let v22 = Fv2::first(v21, Fv2::bad(s2_sub2, s2_sub, 31));  // replica: Byzantine submission identical
  let v23 = Fv2::first(v22, Fv2::bad(vmerge2, vmerge, 31));  // replica: verified merge identical
  let v24 = Fv2::first(v23, Fv2::bad(nmerge2, nmerge, 31));  // replica: naive merge identical
  let v25 = Fv2::first(v24, Fv2::bad(post_w2, post_w, 31));  // replica: post-merge identical
  //   FED-6 · the statistical-defense negative controls (the comparison arms).
  let c0 = Fv2::first(v25, Fv2::bad(srt0, 4, 32));           // sorted[0] = 4  (honest extreme)
  let c1 = Fv2::first(c0, Fv2::bad(srt1, 8, 32));            // sorted[1] = 8  (Byzantine interior)
  let c2 = Fv2::first(c1, Fv2::bad(srt2, 28, 32));           // sorted[2] = 28 (Byzantine interior)
  let c3 = Fv2::first(c2, Fv2::bad(srt3, 36, 32));           // sorted[3] = 36 (honest extreme; order correct)
  let c4 = Fv2::first(c3, Fv2::bad(trimmed, 18, 33));        // FED-6: trimmed mean == 18 (hand-derived)
  let c5 = Fv2::first(c4, Fv2::bad(trim_acc_v, 0, 34));      // FED-6: trim ACCEPTED the Byzantine pair (verdict-sum 0)
  let c6 = Fv2::first(c5, Fv2::bad(trim_rej_v, 2, 34));      // FED-6: trim REJECTED the honest pair (verdict-sum 2)
  let c7 = Fv2::first(c6, Fv2::bad(med, 18, 35));            // FED-6: median == 18 (interior pair, == trimmed)
  let c8 = Fv2::first(c7, Fv2::differ(trimmed, vmerge, 36)); // FED-6: trimmed (18) != verified merge (20)
  let c9 = Fv2::first(c8, Fv2::differ(med, vmerge, 36));     // FED-6: median (18)  != verified merge (20)
  let c10 = Fv2::first(c9, Fv2::bad(step20, 28, 37));        // step-1 from the verified 20 = 28
  let c11 = Fv2::first(c10, Fv2::bad(step18, 27, 37));       // step-1 from the trimmed 18 = 27
  let verdict = Fv2::first(c11, Fv2::differ(step18, step20, 37)); // FED-6: 27 != 28 — the first-step divergence
  match verdict == 0 {
    true  -> 42
    false -> verdict
  }
}
