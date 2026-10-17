// Probes — the CkLang-native `test fn` surface of the compose stone, in two
// halves. HALF ONE: the PURE logic — the composed-function algebra (the 2-lane
// block dot `dot2`, then the scalar new-layer `layer`, folded at the hand
// constants) and the certificate-compare fold (`bad`/`bad_gt`/`first`: a compare
// returns 0 IFF bit-equal). HALF TWO: the MEMORY kernels — stage-1 training replay
// (converges to the certified words), the frozen-injection forward (reproduces the
// certified output IN PLACE), the freezing law (train stage 2, then assert the
// block words AND the guard sentinel bit-unchanged), and the composed descent step
// (loss decreases with the block frozen) — asserted through CkLang's OWN `test fn`
// surface, over regions a `test fn` acquires and fills. Every test below PASSES.
//
// THE PER-MODULE MEMORY WALL (the Back.ckh erratum, plan_training.md §6.5). A
// `test fn` may `os_acquire`/`Floor::store` directly and may call a CROSS-MODULE
// kernel that loads/stores per element (`Tensor::dot`, `Tensor::backward_dot`,
// `Tensor::sgd_update`, `Cmp::block_step`, `Cmp::compose_step`) — those LOWER and
// run green. What still walls is a `Floor::load` emitted in THIS module; so every
// region READ routes through `Cmp::lane` (one module boundary away). NO new
// intrinsic, NO floor change, NO softmax/exp/`/`/float — pure CkLang.

mod Probes

// ── HALF ONE: the pure logic (no memory) ─────────────────────────────────────

// The block forward as a pure fold: the certified output `fb(x) = 16 + 16 = 32`,
// and two points on the certified trajectory (`W=0 → 0`, `W=8 → 16`). The block's
// function is fully determined by its two weight words — bit-identity of those
// words IS identity of this fold.
test fn block_forward_folds_to_certified_output() effect Assert {
  Assert::equal(Cmp::dot2(16, 16, 1, 1), 32, "certified block output fb(x) = 16+16 = 32");
  Assert::equal(Cmp::dot2(0, 0, 1, 1), 0, "pre-training block output is 0 (W=0)");
  Assert::equal(Cmp::dot2(8, 8, 1, 1), 16, "mid-trajectory block output is 16 (W=8)");
}

// The composed function `layer(Wn, fb(x))` at the hand constants: the frozen block
// makes the composed target `T = c·fb(x) = 4·32 = 128` exactly reachable, so the
// new layer must LEARN `c = 4`. `Wn=0` gives the initial pred 0; `Wn=3` the last
// pre-convergence pred 96.
test fn composed_function_algebra() effect Assert {
  Assert::equal(Cmp::layer(0, 32), 0, "initial composed pred (Wn=0) is 0");
  Assert::equal(Cmp::layer(3, 32), 96, "pre-convergence composed pred (Wn=3) is 96");
  Assert::equal(Cmp::layer(4, 32), 128, "at Wn = c = 4 the composed output reaches the target 128");
  Assert::equal(Cmp::layer(4, Cmp::dot2(16, 16, 1, 1)), 128, "fb THEN Wn composed: layer(4, fb(x)) = 128");
}

// The certificate-compare fold: bit-equality returns 0 (survives), any mismatch
// returns the failure code — the exact logic Main folds to prove certificate
// survival. `first` keeps the earliest failure; `bad_gt` is the strict-decrease
// atom of CMP-3.
test fn certificate_compare_and_verdict_atoms() effect Assert {
  Assert::equal(Cmp::bad(16, 16, 12), 0, "bit-equal witness word → 0 (certificate survives)");
  Assert::equal(Cmp::bad(16, 17, 12), 12, "a one-bit divergence → the failure code 12");
  Assert::equal(Cmp::first(0, 12), 12, "first: no prior failure → take the next result");
  Assert::equal(Cmp::first(11, 12), 11, "first: an earlier failure wins");
  Assert::equal(Cmp::bad_gt(16384, 4096, 16), 0, "L0 > L1 (strict decrease) → 0");
  Assert::equal(Cmp::bad_gt(4096, 16384, 16), 16, "a non-decrease → the failure code 16");
}

// ── HALF TWO: the MEMORY kernels, natively tested ────────────────────────────

// STAGE 1 replay: a `test fn` acquires a region, fills Wb=[0,0]/x=[1,1], runs the
// block training loop over the memory kernels, and reads back through `Cmp` — the
// block converges to the certified words [16,16] and the loss curve opens on 1024.
// The certified WORDS are produced by the substrate, not asserted by fiat.
test fn stage1_training_replay_converges_to_certified_words() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let wb  = Alloc::slice(region, 0::usize, 16::usize);
  let x   = Alloc::slice(region, 16::usize, 16::usize);
  let dwb = Alloc::slice(region, 32::usize, 16::usize);
  let dxb = Alloc::slice(region, 48::usize, 16::usize);
  let curve = Alloc::slice(region, 64::usize, 64::usize);
  Cmp::put(wb, 0::usize, 0); Cmp::put(wb, 1::usize, 0);
  Cmp::put(x, 0::usize, 1);  Cmp::put(x, 1::usize, 1);
  let mut i: usize = 0::usize;
  while<32> i < 8::usize {
    let ls = Cmp::block_step(wb, x, dwb, dxb, 32, 3);
    Cmp::put(curve, i, ls);
    mut i with i + 1::usize;
  }
  Assert::equal(Cmp::lane(curve, 0::usize), 1024, "stage-1 opens on loss 1024 (W=0)");
  Assert::equal(Cmp::lane(curve, 3::usize), 16, "stage-1 mid checkpoint loss 16 (W=14)");
  Assert::equal(Cmp::lane(wb, 0::usize), 16, "block lane 0 converges to the certified 16");
  Assert::equal(Cmp::lane(wb, 1::usize), 16, "block lane 1 converges to the certified 16");
  Alloc::os_release(region);
}

// The FROZEN INJECTION forward: seed Wb with the certified words [16,16] and run
// `fb(x)` over the region IN PLACE — the block reproduces its certified output 32,
// and the composed layer at Wn=4 reaches the target 128. This is the in-situ
// re-check as a `test fn`: identical weights ⇒ identical function.
test fn frozen_injection_forward_reproduces_certified_output() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let wb   = Alloc::slice(region, 0::usize, 16::usize);
  let x    = Alloc::slice(region, 16::usize, 16::usize);
  let hvec = Alloc::slice(region, 32::usize, 8::usize);
  let wn   = Alloc::slice(region, 40::usize, 8::usize);
  Cmp::put(wb, 0::usize, 16); Cmp::put(wb, 1::usize, 16);   // inject the certified block
  Cmp::put(x, 0::usize, 1);   Cmp::put(x, 1::usize, 1);
  let h = Tensor::dot(wb, x, 2::usize);
  Assert::equal(h, 32, "frozen block reproduces the certified output fb(x) = 32 in situ");
  Cmp::put(hvec, 0::usize, h);
  Cmp::put(wn, 0::usize, 4);                                 // the learned scale c = 4
  let pred = Tensor::dot(wn, hvec, 1::usize);
  Assert::equal(pred, 128, "the composed model at Wn = 4 reaches the target 128");
  Alloc::os_release(region);
}

// THE FREEZING LAW (CMP-2, the crown): run the FULL stage-2 training loop over the
// memory kernels, then assert the injected block's words are BIT-UNCHANGED and a
// sentinel guard lane immediately adjacent to Wn survives verbatim — the update
// provably stayed inside Wn's one lane, and the block was never addressed. Wn
// itself lands on the learned c = 4.
test fn freezing_law_block_and_guard_bit_unchanged() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let wb    = Alloc::slice(region, 0::usize, 16::usize);
  let x     = Alloc::slice(region, 16::usize, 16::usize);
  let hvec  = Alloc::slice(region, 32::usize, 8::usize);
  let wn    = Alloc::slice(region, 40::usize, 8::usize);
  let guard = Alloc::slice(region, 48::usize, 8::usize);   // adjacent to wn
  let tgt   = Alloc::slice(region, 56::usize, 8::usize);
  let dwn   = Alloc::slice(region, 64::usize, 8::usize);
  let dxn   = Alloc::slice(region, 72::usize, 8::usize);
  let curve = Alloc::slice(region, 80::usize, 64::usize);
  Cmp::put(wb, 0::usize, 16); Cmp::put(wb, 1::usize, 16);  // inject the certified block
  Cmp::put(x, 0::usize, 1);   Cmp::put(x, 1::usize, 1);
  Cmp::put(wn, 0::usize, 0);
  Cmp::put(guard, 0::usize, 777);                          // sentinel adjacent to wn
  Cmp::put(tgt, 0::usize, 128);
  let mut i: usize = 0::usize;
  while<8> i < 8::usize {
    let ls = Cmp::compose_step(wb, x, hvec, wn, tgt, dwn, dxn, 12);
    Cmp::put(curve, i, ls);
    mut i with i + 1::usize;
  }
  Assert::equal(Cmp::lane(wb, 0::usize), 16, "frozen block lane 0 BIT-UNCHANGED after stage 2");
  Assert::equal(Cmp::lane(wb, 1::usize), 16, "frozen block lane 1 BIT-UNCHANGED after stage 2");
  Assert::equal(Cmp::lane(guard, 0::usize), 777, "the guard sentinel survives — the Wn update stayed in its lane");
  Assert::equal(Cmp::lane(wn, 0::usize), 4, "Wn learned the scale c = 4 with the block frozen");
  Assert::equal(Cmp::lane(curve, 7::usize), 0, "stage-2 loss reached exactly 0");
  Alloc::os_release(region);
}

// CMP-3: one composed descent step STRICTLY decreases the loss with the block
// frozen. L0 = 16384; after one `compose_step` (lr = shift 12) the re-forward loss
// L1 = 4096 < L0 — the surrounding layer learns while fb is held fixed.
test fn composed_descent_step_decreases_loss() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let wb    = Alloc::slice(region, 0::usize, 16::usize);
  let x     = Alloc::slice(region, 16::usize, 16::usize);
  let hvec  = Alloc::slice(region, 32::usize, 8::usize);
  let wn    = Alloc::slice(region, 40::usize, 8::usize);
  let tgt   = Alloc::slice(region, 56::usize, 8::usize);
  let dwn   = Alloc::slice(region, 64::usize, 8::usize);
  let dxn   = Alloc::slice(region, 72::usize, 8::usize);
  Cmp::put(wb, 0::usize, 16); Cmp::put(wb, 1::usize, 16);
  Cmp::put(x, 0::usize, 1);   Cmp::put(x, 1::usize, 1);
  Cmp::put(wn, 0::usize, 0);
  Cmp::put(tgt, 0::usize, 128);
  let loss0 = Cmp::compose_step(wb, x, hvec, wn, tgt, dwn, dxn, 12);
  Assert::equal(loss0, 16384, "initial composed loss L0 = 16384");
  let loss1 = Cmp::compose_step(wb, x, hvec, wn, tgt, dwn, dxn, 12);
  Assert::equal(loss1, 4096, "post-step composed loss L1 = 4096");
  Assert::equal(loss0 > loss1, true, "the composition learned: L0 > L1 (strict decrease, block frozen)");
  Assert::equal(Cmp::lane(wb, 0::usize), 16, "the block stayed frozen across the step");
  Alloc::os_release(region);
}
