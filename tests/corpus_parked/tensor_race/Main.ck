// tensor_race — the "Systems Drag Race": the in-language INTEGRITY proof of the
// training pipeline. Everything below — the training loop, the timers, the
// memory samples, the verdicts — is CkLang over the registered floor leaves.
// NOT ONE line of Rust, shell, or Python instruments this stone: the drag race
// measures itself. It is the sibling of tensor_train (which proves ONE neuron
// LEARNS `y = 2x`); this stone re-runs that exact training recipe as a race and
// proves three systems properties the real Gemma-4 QLoRA pipeline
// (../../../scripts/training) demands but can only ASSERT out-of-band in Python.
//
// THE MODEL (identical to tensor_train, replayed as a race). A length-1 weight
// `w = [W]`, input `x = [1]`, fixed-point scale S = 16, target `truth = 2·x·S =
// 32`. Each training step is the full four-kernel recipe over Region tensors:
//   forward   `pred = dot(w, x)`        (Tensor::dot)
//   loss      `ls   = sse(pred, truth)` (Tensor::sse, the vector loss kernel)
//   backward  `dw = dy·x, dx = dy·w`    (Tensor::backward_dot, dy = 2·err)
//   update    `w -= dw >> 2`            (Tensor::sgd_update, lr = 1/4)
// The residual HALVES each step (`err = −32,−16,−8,−4,−2,−1,0`), so the loss is
// the geometric curve 1024,256,64,16,4,1,0,0 and W lands EXACTLY on 32 by iter 6
// (the arithmetic right shift floors the final `−2 >> 2 = −1`). We run a FIXED
// 8 iterations per replica — the honest bound, two past convergence.
//
// ─── THE THREE METRICS (the owner's drag-race protocol) ───────────────────────
//
// DV — DETERMINISTIC VARIANCE == 0 (the integrity test). We run the training
// loop as REPLICAS = 10 independent replicas inside ONE process, each over its
// OWN freshly-carved 128-byte slice of the up-front region (weights, grads,
// pred/truth, and the 8-lane loss curve all separate). After training we
// bit-compare replica 0 against every other replica WORD-FOR-WORD across all 14
// live words (w, x, dw, dx, pred, truth, and the 8 curve lanes): any single-word
// divergence fails the chain. Fixed-point Int lanes have no rounding-order
// freedom, so the only correct answer is TOTAL bit-identity — the proof a
// float pipeline cannot give.
//
// CCR — nanoseconds-to-convergence + STATIC op accounting. `Time::now()` (ns via
// `clock_gettime`) brackets the DV replicas' training; we EMIT the elapsed ns
// (wall time varies — never asserted beyond `> 0`). The op count is STATIC and
// PROVABLE, the primes discipline: one op = one Tensor Region-kernel invocation
// (dot, sse, backward_dot, sgd_update — 4 per step); total =
// `4 × 8 iters × 10 replicas = 320`. We COUNT the invocations dynamically (bump a
// counter each step) and assert the count EQUALS that derived constant — the
// primes `count == 78498` shape. That the op count is knowable in closed form is
// itself the CkLang advantage: bounded-everything means the work is arithmetic,
// not a profiler's guess.
//
// MSR — MEMORY STATICITY, flat across a LONG run (the leak test). We run ONE
// replica (replica 0, already converged) for 100,000 more full training steps —
// the math is at its fixed point (gradients 0, the update is an identity) but the
// WORK still executes every iteration. We sample the process's OWN resident set
// from the kernel by reading `/proc/self/statm` PURELY in CkLang
// (`openat(-100, "/proc/self/statm\0", 0, 0)` → `read_bytes` into an up-front
// scratch slice → digit-accumulate the second whitespace field, resident pages),
// at THREE in-loop checkpoints (iter 1000 after warmup, iter 50000 mid, iter
// 99999 end) and assert resident is IDENTICAL at all three. The /proc read WORKS
// in-container (probed 2026-07-19). The invariant holds because acquisition is
// provably ALL up-front: NO `Alloc::os_acquire` executes inside the 100k loop
// (the statm buffer, scratch, and sample slots are carved before it; the sample
// path is warmed once so its pages fault before the first checkpoint), so no page
// is added and resident cannot drift. Zero allocation in the hot loop is the
// structural guarantee; the kernel's statm reading is the independent witness.
//
// ─── THE RESULTS FILE ─────────────────────────────────────────────────────────
// The measurements ship as raw Int words to "race.results" via the per-emit fd
// discipline (`openat` O_WRONLY|O_CREAT|O_TRUNC=577 mode 420 → `write_bytes` →
// `close`, the Meta.ck shape). ONE write ships 26 little-endian Int words (208
// bytes); the layout is STABLE and parsed by byte offset from the host side
// (`od -A d -t d8` on the host is the reader). The first 8 words are the per-run
// measurements; the trailing 18 are the TRAINED STATE — the material a second,
// separate `ck` invocation is diffed against to MEASURE cross-invocation
// bit-identity (DV-2, plan_training.md §2):
//
//   offset  word  field
//   ─────────────────────────────────────────────────────────────────────────
//   [0]      0    elapsed ns (CCR, emitted — not asserted beyond > 0)
//   [8]      1    ops counted (CCR, dynamic invocation count)
//   [16]     2    ops derived (CCR, closed-form constant 320)
//   [24]     3    statm resident s0 (MSR, warmup checkpoint)
//   [32]     4    statm resident s1 (MSR, mid checkpoint)
//   [40]     5    statm resident s2 (MSR, end checkpoint)
//   [48]     6    replicas (= 10)
//   [56]     7    iters    (= 8)
//   [64..136] 8..17  the FINAL WEIGHT of every replica r0..r9 (10 words) —
//                    all 32 iff DV holds; the cross-invocation weight witness
//   [144..200] 18..25 replica 0's full 8-lane LOSS CURVE (8 words:
//                    1024,256,64,16,4,1,0,0) — the cross-invocation curve witness
//
// Words 8..25 (10 weights + 8 curve lanes) are the 18 STATE words the runner
// bit-compares across separate invocations. Words 0..7 (timings, statm) vary
// run to run BY DESIGN and are NOT part of the cross-invocation comparison.
//
// VERDICT: exit 42 iff DV == 0, replica 0 converged (W = 32, loss 0), MSR flat,
// and the counted ops equal the derived constant. Distinct codes (10..18) name
// the first failing check via the `first` fold. All memory work lives under
// `fn main`; the PURE cores (the fold, the op arithmetic, the digit step) are
// asserted natively in Probes.ck (the memory wall follows the call graph).

mod Main

// The PURE cores — op arithmetic (CCR), the digit-accumulate step (MSR), and the
// verdict/fold atoms (DV) — live in the `Race` module (Race.ckh/.ck) so BOTH
// this file (which runs them over regions) and Probes.ck (which asserts them)
// call the one definition. The memory wall (debt #57) severs the test fns from
// the Region kernels below, never from those pure cores.

// ── The replica geometry (byte offsets within one 128-byte replica slice) ──
// w@0 · x@8 · dw@16 · dx@24 · pred@32 · truth@40 · curve@48 (8 lanes → 48..112).
fn replica_slice(base: Region, r: usize) -> Region = Alloc::slice(base, r * 128::usize, 128::usize)

// ── The training step: the full four-kernel recipe over one replica slice ──
// Each Region-kernel call is its own statement (no two-region call in one dense
// expression — RouteParser §7). Returns the pre-update loss so the caller plots
// the curve.
fn train_step(rep: Region, truth: Int, lr: Int) -> Int {
  let w     = Alloc::slice(rep, 0::usize, 8::usize);
  let x     = Alloc::slice(rep, 8::usize, 8::usize);
  let dw    = Alloc::slice(rep, 16::usize, 8::usize);
  let dx    = Alloc::slice(rep, 24::usize, 8::usize);
  let predr = Alloc::slice(rep, 32::usize, 8::usize);
  let truthr = Alloc::slice(rep, 40::usize, 8::usize);
  let pred = Tensor::dot(w, x, 1::usize);
  Floor::store::<Int>(Floor::address_at(predr, 0::usize), pred);
  let ls = Tensor::sse(predr, truthr, 1::usize);
  let err = Tensor::err_of(pred, truth);
  let dy = Tensor::dloss(err);
  Tensor::backward_dot(w, x, dy, dw, dx, 1::usize);
  Tensor::sgd_update(w, dw, 1::usize, lr);
  ls
}

// ── One replica: init the neuron WRONG (W=0, x=1), run the 8-iter loop, record
// the loss curve, and bump the shared op counter 4 per step (one per kernel). ──
fn run_replica(rep: Region, stats: Region, truth: Int, lr: Int) -> Unit {
  let w      = Alloc::slice(rep, 0::usize, 8::usize);
  let x      = Alloc::slice(rep, 8::usize, 8::usize);
  let truthr = Alloc::slice(rep, 40::usize, 8::usize);
  let curve  = Alloc::slice(rep, 48::usize, 64::usize);
  Floor::store::<Int>(Floor::address_at(w, 0::usize), 0);
  Floor::store::<Int>(Floor::address_at(x, 0::usize), 1);
  Floor::store::<Int>(Floor::address_at(truthr, 0::usize), truth);
  let mut i: usize = 0::usize;
  while<8> i < 8::usize {
    let ls = train_step(rep, truth, lr);
    Floor::store::<Int>(Floor::address_at(curve, i * 8::usize), ls);
    let c = Floor::load::<Int>(Floor::address_at(stats, 0::usize));
    Floor::store::<Int>(Floor::address_at(stats, 0::usize), c + 4);
    mut i with i + 1::usize;
  }
}

// ── DV: word-for-word replica comparison ──

// Compare word `off` of two replicas: 0 when identical, 1 when they differ.
// Two separate loads then compare (the Bytes::byte_eq shape — no two-region call
// inside one expression).
fn word_eq(a: Region, b: Region, off: usize) -> Int {
  let av = Floor::load::<Int>(Floor::address_at(a, off));
  let bv = Floor::load::<Int>(Floor::address_at(b, off));
  match av == bv {
    true  -> 0
    false -> 1
  }
}

// Does replica `r` match replica 0 across all 14 live words (0..112 step 8:
// w, x, dw, dx, pred, truth, and the 8 curve lanes)? 0 iff bit-identical.
fn replica_matches(base: Region, r: usize) -> Int {
  let r0 = replica_slice(base, 0::usize);
  let rr = replica_slice(base, r);
  let mut off: usize = 0::usize;
  let mut diff: Int = 0;
  while<14> off < 112::usize {
    let d = word_eq(r0, rr, off);
    mut diff with Race::first(diff, d);
    mut off with off + 8::usize;
  }
  diff
}

// The full DV check: fold `replica_matches` over replicas 1..9. 0 iff every
// replica is bit-identical to replica 0 — Deterministic Variance == 0.
fn dv_check(base: Region) -> Int {
  let mut r: usize = 1::usize;
  let mut acc: Int = 0;
  while<10> r < 10::usize {
    let m = replica_matches(base, r);
    mut acc with Race::first(acc, m);
    mut r with r + 1::usize;
  }
  acc
}

// ── MSR: read /proc/self/statm resident pages, PURE CkLang ──

// Read resident pages (the SECOND whitespace field of /proc/self/statm) using
// caller-provided buffers (acquired up front — NO os_acquire on this path, so it
// is safe to call inside the hot loop). Every store is UNCONDITIONAL with a
// match-chosen value (the RouteParser::parse_int law: no store lives in a match
// arm). `scratch` words: [0] cursor · [8] acc · [16] field0 · [24] field1 ·
// [32] field count.
fn sample_resident(buf: Region, scratch: Region) -> Int {
  let fd = Floor::openat(-100, "/proc/self/statm\0"::String, 0, 0);
  let n = Floor::read_bytes(fd, buf, 200);
  Floor::close(fd);
  Floor::store::<Int>(Floor::address_at(scratch, 0::usize), 0);
  Floor::store::<Int>(Floor::address_at(scratch, 8::usize), 0);
  Floor::store::<Int>(Floor::address_at(scratch, 16::usize), 0);
  Floor::store::<Int>(Floor::address_at(scratch, 24::usize), 0);
  Floor::store::<Int>(Floor::address_at(scratch, 32::usize), 0);
  while<256> Floor::load::<Int>(Floor::address_at(scratch, 0::usize)) < n && Floor::load::<Int>(Floor::address_at(scratch, 32::usize)) < 2 {
    let i = Floor::load::<Int>(Floor::address_at(scratch, 0::usize));
    let b = Floor::load::<u8>(Floor::address_at(buf, i::usize));
    let d = b::Int - 48;
    let isdigit = match d >= 0 && d <= 9 { true -> 1  false -> 0 };
    let acc = Floor::load::<Int>(Floor::address_at(scratch, 8::usize));
    let fc  = Floor::load::<Int>(Floor::address_at(scratch, 32::usize));
    let newacc = match isdigit == 1 { true -> Race::accum_digit(acc, b::Int)  false -> 0 };
    let boundary = match isdigit == 1 { true -> 0  false -> 1 };
    let slotoff: usize = 16::usize + (fc::usize * 8::usize);
    let prev = Floor::load::<Int>(Floor::address_at(scratch, slotoff));
    let newslot = match boundary == 1 { true -> acc  false -> prev };
    let newfc = match boundary == 1 { true -> fc + 1  false -> fc };
    Floor::store::<Int>(Floor::address_at(scratch, slotoff), newslot);
    Floor::store::<Int>(Floor::address_at(scratch, 8::usize), newacc);
    Floor::store::<Int>(Floor::address_at(scratch, 32::usize), newfc);
    Floor::store::<Int>(Floor::address_at(scratch, 0::usize), i + 1);
  }
  Floor::load::<Int>(Floor::address_at(scratch, 24::usize))
}

// The MSR loop: run replica 0's converged state for 100,000 more full training
// steps, sampling resident pages at three in-loop checkpoints into `samp`
// ([0] s0 · [8] s1 · [16] s2). The sample path is warmed ONCE before the loop so
// its pages fault before the first checkpoint (all three then read a steady
// working set). The while<100000> bound is exact: the loop runs i = 0..99999.
fn msr_run(rep: Region, statmbuf: Region, scratch: Region, samp: Region, truth: Int, lr: Int) -> Unit {
  let warm = sample_resident(statmbuf, scratch);
  Floor::store::<Int>(Floor::address_at(samp, 0::usize), warm);
  Floor::store::<Int>(Floor::address_at(samp, 8::usize), warm);
  Floor::store::<Int>(Floor::address_at(samp, 16::usize), warm);
  let mut j: usize = 0::usize;
  while<100000> j < 100000::usize {
    let ls = train_step(rep, truth, lr);
    Floor::store::<Int>(Floor::address_at(samp, 24::usize), ls);
    let at0: Int = match j == 1000::usize  { true -> 1  false -> 0 };
    let at1: Int = match j == 50000::usize { true -> 1  false -> 0 };
    let at2: Int = match j == 99999::usize { true -> 1  false -> 0 };
    let s0now = match at0 == 1 { true -> sample_resident(statmbuf, scratch)  false -> Floor::load::<Int>(Floor::address_at(samp, 0::usize)) };
    Floor::store::<Int>(Floor::address_at(samp, 0::usize), s0now);
    let s1now = match at1 == 1 { true -> sample_resident(statmbuf, scratch)  false -> Floor::load::<Int>(Floor::address_at(samp, 8::usize)) };
    Floor::store::<Int>(Floor::address_at(samp, 8::usize), s1now);
    let s2now = match at2 == 1 { true -> sample_resident(statmbuf, scratch)  false -> Floor::load::<Int>(Floor::address_at(samp, 16::usize)) };
    Floor::store::<Int>(Floor::address_at(samp, 16::usize), s2now);
    mut j with j + 1::usize;
  }
}

fn main() -> Int {
  let base = Alloc::os_acquire(32768::usize);
  // Region map (all up-front — nothing is acquired after this point):
  //   replicas 0..1280 (10 × 128) · stats 1280 · statmbuf 1344 · scratch 1600 ·
  //   samp 1664 · results 1728.
  let stats    = Alloc::slice(base, 1280::usize, 64::usize);
  let statmbuf = Alloc::slice(base, 1344::usize, 256::usize);
  let scratch  = Alloc::slice(base, 1600::usize, 64::usize);
  let samp     = Alloc::slice(base, 1664::usize, 64::usize);
  let results  = Alloc::slice(base, 1728::usize, 208::usize);
  Floor::store::<Int>(Floor::address_at(stats, 0::usize), 0);

  let truth = (2 * 1) * 16;

  // ── CCR + DV: bracket the 10-replica training with the ns clock. ──
  let t_start = Time::now();
  let mut r: usize = 0::usize;
  while<10> r < 10::usize {
    let rep = replica_slice(base, r);
    run_replica(rep, stats, truth, 2);
    mut r with r + 1::usize;
  }
  let t_end = Time::now();
  let elapsed = t_end - t_start;

  // DV: every replica bit-identical to replica 0.
  let dv = dv_check(base);

  // Replica 0's convergence witnesses (curve[0] = 1024, curve[6] = 0, W = 32).
  let rep0 = replica_slice(base, 0::usize);
  let curve0 = Alloc::slice(base, 48::usize, 64::usize);
  let c0 = Floor::load::<Int>(Floor::address_at(curve0, 0::usize));
  let c6 = Floor::load::<Int>(Floor::address_at(curve0, 48::usize));
  let fw = Floor::load::<Int>(Floor::address_at(rep0, 0::usize));

  // ── MSR: 100k more steps on replica 0, resident sampled at three points. ──
  msr_run(rep0, statmbuf, scratch, samp, truth, 2);
  let s0 = Floor::load::<Int>(Floor::address_at(samp, 0::usize));
  let s1 = Floor::load::<Int>(Floor::address_at(samp, 8::usize));
  let s2 = Floor::load::<Int>(Floor::address_at(samp, 16::usize));

  // ── The op accounting: counted vs derived. ──
  let ops = Floor::load::<Int>(Floor::address_at(stats, 0::usize));
  let derived = Race::derived_ops();

  // ── Emit the results file (per-emit fd discipline; measurements, not asserts). ──
  Floor::store::<Int>(Floor::address_at(results, 0::usize), elapsed);
  Floor::store::<Int>(Floor::address_at(results, 8::usize), ops);
  Floor::store::<Int>(Floor::address_at(results, 16::usize), derived);
  Floor::store::<Int>(Floor::address_at(results, 24::usize), s0);
  Floor::store::<Int>(Floor::address_at(results, 32::usize), s1);
  Floor::store::<Int>(Floor::address_at(results, 40::usize), s2);
  Floor::store::<Int>(Floor::address_at(results, 48::usize), Race::replicas_c());
  Floor::store::<Int>(Floor::address_at(results, 56::usize), Race::iters_c());

  // ── The TRAINED STATE (words 8..25): the cross-invocation bit-identity material.
  // A second, separate `ck` invocation is diffed against these 18 words to MEASURE
  // DV-2 (plan_training.md §2). The timings/statm above vary run to run; these do
  // not — every replica's final weight is 32, and replica 0's curve is fixed.
  // Words 8..17: the final weight of each replica r0..r9 (offset 64 + r·8).
  let mut rw: usize = 0::usize;
  while<10> rw < 10::usize {
    let repw = replica_slice(base, rw);
    let wv = Floor::load::<Int>(Floor::address_at(repw, 0::usize));
    Floor::store::<Int>(Floor::address_at(results, 64::usize + (rw * 8::usize)), wv);
    mut rw with rw + 1::usize;
  }
  // Words 18..25: replica 0's full 8-lane loss curve (offset 144 + lane·8).
  let mut cw: usize = 0::usize;
  while<8> cw < 8::usize {
    let cv = Floor::load::<Int>(Floor::address_at(curve0, cw * 8::usize));
    Floor::store::<Int>(Floor::address_at(results, 144::usize + (cw * 8::usize)), cv);
    mut cw with cw + 1::usize;
  }

  let fd = Floor::openat(-100, "race.results\0"::String, 577, 420);
  Floor::write_bytes(fd, results, 208);
  Floor::close(fd);

  Alloc::os_release(base);

  // ── The verdict fold — first failing check names itself (10..18), else 42. ──
  let v0 = Race::req(fw == 32, 10);              // replica 0 learned W = 32 (= 2.0 in S=16)
  let v1 = Race::first(v0, Race::req(c6 == 0, 11));    // its loss converged to exactly 0 by iter 6
  let v2 = Race::first(v1, Race::req(c0 == 1024, 12)); // its initial loss was the geometric head 1024
  let v3 = Race::first(v2, Race::req(dv == 0, 13));    // DV == 0: all 10 replicas bit-identical
  let v4 = Race::first(v3, Race::req(s0 > 0, 14));     // MSR: statm read yielded a positive resident set
  let v5 = Race::first(v4, Race::req(s0 == s1, 15));   // MSR: resident flat warmup → mid
  let v6 = Race::first(v5, Race::req(s1 == s2, 16));   // MSR: resident flat mid → end
  let v  = Race::first(v6, Race::req(ops == derived, 17)); // CCR: counted ops == the derived constant 320
  match v == 0 {
    true  -> match elapsed > 0 {           // CCR: the clock advanced (measured, not asserted beyond > 0)
      true  -> 42
      false -> 18
    }
    false -> v
  }
}
