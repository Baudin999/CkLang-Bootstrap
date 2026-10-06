// tensor_compose — the "certified block injection" stone (plan_ai.md §2, C1). A
// trained, CERTIFIED block survives into a larger model with its certificates
// intact. On a bit-deterministic substrate, bit-identity of weights ⇒ identity of
// function; "frozen" is a provable sentinel claim; so certification COMPOSES (the
// anti-recertification result). Two stages, integer-native, pure CkLang over
// `Tensor.ck` + `Alloc` — NO softmax, NO exp, NO `/`, NO float; NOTHING added to
// the floor or to `Tensor.ck` (compose is REUSE of the six prior stones' kernels).
// The full hand tables (stage-1 trajectory, stage-2 trajectory, the guard layout,
// the results byte layout) live in Cmp.ckh. In one breath:
//
//   STAGE 1  train + certify the block:  Wb=[0,0], x=[1,1], lr=shift 3, truth=32
//            → Wb=[16,16] (loss 1024→256→64→16→4→0), fb(x)=32 the certified output.
//            The certificate = this proof chain + a weights witness copied into
//            wb_cert AND emitted to compose.results.
//   STAGE 2  inject FROZEN, train the surroundings:  x → fb(x) [Wb IN PLACE] → Wn
//            → out;  T = c·fb(x) = 4·32 = 128, lr=shift 12, train ONLY Wn
//            → Wn: 0→2→3→4 (loss 16384→4096→1024→0). Wb is never addressed by
//            sgd_update, so it stays [16,16]; a guard sentinel (777) adjacent to
//            Wn survives bit-unchanged (layout-safety).
//
// THE CLAIMS (exit 42 iff all hold; 10..18 name the FIRST failure):
//   CMP-1 certificate survival — post-stage-2 Wb bit-equals the witness AND fb(x)
//         re-run IN SITU reproduces the certified output 32 (a WITNESS of
//         det-kernels ⇒ bit-identity ⇒ identity-of-function ⇒ the ledger holds).
//   CMP-2 provable freezing — Wb bit-equals the witness AND the guard sentinel is
//         bit-unchanged (the block's gradient path is formed but never applied).
//   CMP-3 the composition learns — stage-2 loss strictly decreases to EXACTLY 0
//         with the block frozen; Wn lands on c = 4.
//   CMP-4 DEFERRED — adapters / representation mismatch / effective composition in
//         general are empirical and NOT claimed; only freezing + survival are.
//
// THE NATIVE TESTS live in Probes.ck (pure algebra + the memory kernels, all
// green). Emits compose.results (12 deterministic words; the per-emit fd
// discipline, the Meta.ck shape) — every word hand-derivable, so the runner
// byte-compares the WHOLE file across separate invocations.

mod Main

fn main() -> Int {
  let region = Alloc::os_acquire(65536::usize);
  // ── Stage-1 block training tensors (2-lane). ──
  let wb     = Alloc::slice(region, 0::usize, 16::usize);    // block weight (trained then FROZEN)
  let x      = Alloc::slice(region, 16::usize, 16::usize);   // input [1,1] (cert input AND pipeline input)
  let dwb    = Alloc::slice(region, 32::usize, 16::usize);   // block weight grad (stage 1)
  let dxb    = Alloc::slice(region, 48::usize, 16::usize);   // block input grad (written, unused)
  let curve1 = Alloc::slice(region, 64::usize, 64::usize);   // stage-1 loss curve (8 lanes)
  // ── The certified-copy region (the weights witness). ──
  let wb_cert = Alloc::slice(region, 128::usize, 16::usize); // certified Wb words, verbatim
  // ── Stage-2 pipeline tensors. ──
  let hvec   = Alloc::slice(region, 144::usize, 8::usize);   // block output h = fb(x)
  let wn     = Alloc::slice(region, 152::usize, 8::usize);   // new layer weight (trained)
  let guard  = Alloc::slice(region, 160::usize, 8::usize);   // sentinel, ADJACENT to wn (layout-safety)
  let tgt    = Alloc::slice(region, 168::usize, 8::usize);   // stage-2 target T = 128
  let dwn    = Alloc::slice(region, 176::usize, 8::usize);   // new layer grad
  let dxn    = Alloc::slice(region, 184::usize, 8::usize);   // block-output grad (dh) — machinery witness
  let curve2 = Alloc::slice(region, 192::usize, 64::usize);  // stage-2 loss curve (8 lanes)
  // ── The results slice. ──
  let results = Alloc::slice(region, 256::usize, 96::usize);

  // ═══ STAGE 1 — train + certify the block. ═══
  Cmp::put(wb, 0::usize, 0); Cmp::put(wb, 1::usize, 0);   // Wb = [0,0] (wrong)
  Cmp::put(x, 0::usize, 1);  Cmp::put(x, 1::usize, 1);    // x  = [1,1]
  let truth = 32;                                          // block target (the 2-lane sum reaches 32)
  let mut i1: usize = 0::usize;
  while<32> i1 < 32::usize {
    let ls = Cmp::block_step(wb, x, dwb, dxb, truth, 3);
    Cmp::put(curve1, i1, ls);
    i1 with mut i1 + 1::usize;
  }
  // Certify: copy the trained words into the witness region + read the checkpoints.
  let cwb0 = Cmp::lane(wb, 0::usize);   // 16
  let cwb1 = Cmp::lane(wb, 1::usize);   // 16
  Cmp::put(wb_cert, 0::usize, cwb0);
  Cmp::put(wb_cert, 1::usize, cwb1);
  let s1_pred = Tensor::dot(wb, x, 2::usize);                     // 32
  let s1_loss = Tensor::loss(Tensor::err_of(s1_pred, truth));     // 0 (converged)

  // ═══ STAGE 2 — inject FROZEN, train ONLY Wn. ═══
  Cmp::put(wn, 0::usize, 0);                    // new layer starts wrong
  let wn_init = Cmp::lane(wn, 0::usize);        // 0
  Cmp::put(guard, 0::usize, 777);               // sentinel adjacent to wn's lane
  Cmp::put(tgt, 0::usize, 128);                 // T = c·fb(x) = 4·32
  let mut i2: usize = 0::usize;
  while<8> i2 < 8::usize {
    let ls2 = Cmp::compose_step(wb, x, hvec, wn, tgt, dwn, dxn, 12);
    Cmp::put(curve2, i2, ls2);
    i2 with mut i2 + 1::usize;
  }

  // ── CMP-1 in-situ re-check: re-run the block's forward on its certification
  //    input, using Wb IN PLACE inside the composed model — reproduce fb(x) = 32. ──
  let insitu = Tensor::dot(wb, x, 2::usize);                 // 32
  Cmp::put(hvec, 0::usize, insitu);
  let pred_f = Tensor::dot(wn, hvec, 1::usize);              // 4·32 = 128
  let loss_f = Tensor::loss(Tensor::err_of(pred_f, 128));    // 0

  // ── Read every verdict value into locals BEFORE release (the Fed law). ──
  let fwb0 = Cmp::lane(wb, 0::usize);        // post-stage-2 Wb[0] = 16
  let fwb1 = Cmp::lane(wb, 1::usize);        // post-stage-2 Wb[1] = 16
  let vcwb0 = Cmp::lane(wb_cert, 0::usize);  // certified witness Wb[0] = 16
  let vcwb1 = Cmp::lane(wb_cert, 1::usize);  // certified witness Wb[1] = 16
  let gword = Cmp::lane(guard, 0::usize);    // 777 (bit-unchanged)
  let wn_final = Cmp::lane(wn, 0::usize);    // 4 (learned c)
  let loss_start = Cmp::lane(curve1, 0::usize);  // 1024
  let loss_mid = Cmp::lane(curve1, 3::usize);    // 16
  let l0 = Cmp::lane(curve2, 0::usize);          // 16384
  let l1 = Cmp::lane(curve2, 1::usize);          // 4096

  // ── The check folds (each names its failure code). ──
  //   Stage-1 certification: final weights + trajectory checkpoints (code 10), loss (11).
  let c_s1w = Cmp::first(Cmp::bad(fwb0, 16, 10), Cmp::bad(fwb1, 16, 10));
  let c_s1curve = Cmp::first(Cmp::bad(loss_start, 1024, 10), Cmp::bad(loss_mid, 16, 10));
  let c_s1loss = Cmp::bad(s1_loss, 0, 11);
  //   CMP-1 certificate survival: bit-equal witness (12) + in-situ re-check (13).
  let c_survive = Cmp::first(Cmp::bad(fwb0, vcwb0, 12),
                  Cmp::first(Cmp::bad(fwb1, vcwb1, 12),
                  Cmp::first(Cmp::bad(fwb0, 16, 12),
                             Cmp::bad(fwb1, 16, 12))));
  let c_insitu = Cmp::bad(insitu, 32, 13);
  //   CMP-2 provable freezing: the guard sentinel bit-unchanged (14).
  let c_freeze = Cmp::bad(gword, 777, 14);
  //   CMP-3 the composition learns: L0 (15), strict decrease (16), converged (17), Wn=c (18).
  let c_l0 = Cmp::bad(l0, 16384, 15);
  let c_dec = Cmp::bad_gt(l0, l1, 16);
  let c_conv = Cmp::bad(loss_f, 0, 17);
  let c_wn = Cmp::bad(wn_final, 4, 18);

  // ── Emit compose.results (12 deterministic words). ──
  Cmp::put(results, 0::usize, vcwb0);   Cmp::put(results, 1::usize, vcwb1);
  Cmp::put(results, 2::usize, fwb0);    Cmp::put(results, 3::usize, fwb1);
  Cmp::put(results, 4::usize, wn_init); Cmp::put(results, 5::usize, wn_final);
  Cmp::put(results, 6::usize, s1_loss); Cmp::put(results, 7::usize, l0);
  Cmp::put(results, 8::usize, l1);      Cmp::put(results, 9::usize, loss_f);
  Cmp::put(results, 10::usize, gword);  Cmp::put(results, 11::usize, insitu);
  let fd = Floor::openat(-100, "compose.results\0"::String, 577, 420);
  Floor::write_bytes(fd, results, 96);
  Floor::close(fd);

  Alloc::os_release(region);

  // ── The verdict fold — first failing check names itself (10..18), else 42. ──
  let v0 = c_s1w;                              // stage-1 final block weights
  let v1 = Cmp::first(v0, c_s1curve);          // stage-1 trajectory checkpoints
  let v2 = Cmp::first(v1, c_s1loss);           // stage-1 converged (loss 0)
  let v3 = Cmp::first(v2, c_survive);          // CMP-1 bit-equal witness
  let v4 = Cmp::first(v3, c_insitu);           // CMP-1 in-situ re-check
  let v5 = Cmp::first(v4, c_freeze);           // CMP-2 guard sentinel bit-unchanged
  let v6 = Cmp::first(v5, c_l0);               // CMP-3 initial loss
  let v7 = Cmp::first(v6, c_dec);              // CMP-3 loss STRICTLY decreased
  let v8 = Cmp::first(v7, c_conv);             // CMP-3 converged exactly
  let verdict = Cmp::first(v8, c_wn);          // CMP-3 Wn learned c = 4
  match verdict == 0 {
    true  -> 42
    false -> verdict
  }
}
