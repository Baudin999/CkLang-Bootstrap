// Unl — impl: the shared region accessors, the verdict atoms, the PURE
// checkpoint-index arithmetic, and the memory kernels that TRAIN a schedule while
// SNAPSHOTTING sparse checkpoints, RESUME from a checkpoint and replay a suffix,
// UNLEARN a sample by checkpoint-resumed replay, and CHECKPOINT-SPACED-BISECT the
// influence onset. Public surface + the checkpoint-idiom / unlearn / exactness /
// BIS-3 prose in Unl.ckh. `put`/`lane` are the cross-module memory doorway that
// makes the kernels test-reachable (the per-module memory wall, plan_training.md
// §6.5); `step1` is the PURE training step (the tensor_train recipe collapsed to
// one scalar weight — it REUSES `Tensor::err_of`/`dloss`/`grad_w`/`sgd_step`, no
// new arithmetic). One law, two call sites (Main + Probes).

mod Unl

fn put(r: Region, i: usize, v: Int) -> Unit = Floor::store::<Int>(Floor::address_at(r, i * 8::usize), v)

fn lane(r: Region, i: usize) -> Int = Floor::load::<Int>(Floor::address_at(r, i * 8::usize))

fn bad(got: Int, want: Int, code: Int) -> Int {
  match got == want {
    true  -> 0
    false -> code
  }
}

// The NON-VACUITY atom: 0 when `a` and `b` DIFFER (the sample genuinely changed
// the model — unlearning was not vacuous), else the failure `code`. The mirror of
// `bad`.
fn bad_ne(a: Int, b: Int, code: Int) -> Int {
  match a != b {
    true  -> 0
    false -> code
  }
}

fn first(sofar: Int, next: Int) -> Int {
  match sofar == 0 {
    true  -> next
    false -> sofar
  }
}

// ── The PURE arithmetic (no memory) — natively `test fn`-provable ──────────────

// The resume STEP index `p = ⌊u/K⌋·K`, derived WITHOUT division: with K a power of
// two, `⌊u/K⌋·K` is the sanctioned shifts `(u >> log2K) << log2K` — clear the low
// log2K bits. `resume_step(5,1) = (2)<<1 = 4`; `resume_step(7,2) = (1)<<2 = 4`.
fn resume_step(u: usize, log2k: usize) -> usize = (u >> log2k) << log2k

// The resume checkpoint ARRAY index `j = ⌊u/K⌋ = u >> log2K` — and `p = j << log2K`,
// so `cp[j]` is the weight at step p. `resume_cp(5,1) = 2`.
fn resume_cp(u: usize, log2k: usize) -> usize = u >> log2k

// Is `i` a checkpoint boundary (a multiple of K)? Clearing then restoring the low
// bits leaves `i` unchanged IFF it had none set: `(i>>log2K)<<log2K == i`. The
// sanctioned-shift divisibility test — no `%`. True at 0,2,4,6 for K=2.
fn is_boundary(i: usize, log2k: usize) -> Bool = ((i >> log2k) << log2k) == i

// The influence delta `original − unlearned` — "what that sample did," a
// deterministic hand-derived number. `influence(40,32) = 8` (nonzero — the sample
// mattered); `influence(32,32) = 0` would be a vacuous unlearn.
fn influence(original: Int, unlearned: Int) -> Int = original - unlearned

// ONE training step of the schedule, PURE: `pred = w·x`, `err = pred − truth`,
// `dw = 2·err·x`, `w := w − (dw >> lr_shift)`. The tensor_train recipe over a
// SINGLE scalar weight — a length-1 `dot` is just `w·x`, so the Region loop
// collapses and the step is the four PURE `Tensor` cores composed. REUSES
// `Tensor::err_of`/`dloss`/`grad_w`/`sgd_step`, no new arithmetic; run_schedule /
// unlearn / replay_from_cp apply it per sample.
fn step1(w: Int, x: Int, truth: Int, lr_shift: Int) -> Int {
  let pred = w * x;
  let err = Tensor::err_of(pred, truth);
  let dy = Tensor::dloss(err);
  let dw = Tensor::grad_w(dy, x);
  Tensor::sgd_step(w, dw, lr_shift)
}

// ── The DATASET — one definition shared by Main and Probes ────────────────────

// Fill the 8-lane truth table `T = [32,32,32,32,32,96,32,32]`: the y=2x line at
// x=1 (truth 32) with the OUTLIER at u = 5 (truth 96 — a point claiming y=6). The
// sample the stone REMOVES. ONE definition so both call sites train the identical
// schedule.
fn load_dataset(t: Region) -> Unit {
  put(t, 0::usize, 32);
  put(t, 1::usize, 32);
  put(t, 2::usize, 32);
  put(t, 3::usize, 32);
  put(t, 4::usize, 32);
  put(t, 5::usize, 96);
  put(t, 6::usize, 32);
  put(t, 7::usize, 32);
}

// ── The memory kernels — train+snapshot, resume, unlearn, bisect ──────────────

// RUN ONE SCHEDULE into `hist` (the full trajectory `W_0..W_N`, recorded ONLY as a
// witness reference) while SNAPSHOTTING sparse checkpoints into `cp` — the durable
// idiom: at each boundary `i = j·K` record `cp[j] = W_i` (the weight BEFORE step
// i). The conditional snapshot obeys the store-never-in-a-match-arm law: the store
// is UNCONDITIONAL to a match-CHOSEN LANE — a real cp lane at a boundary, else the
// dump lane `ncp` (overwritten and ignored). `skip_idx == N` runs the schedule
// intact; `skip_idx == u` runs it WITHOUT u (a no-op at step u — the applied update
// chosen as the current W). Writes `stats[0] = final W`, `stats[1] = applied
// updates`. Deterministic and replay-exact. The while<8> bound is exactly N.
fn run_schedule(w: Region, hist: Region, cp: Region, stats: Region, truths: Region, skip_idx: usize, n: usize, lr: Int, log2k: usize, ncp: usize) -> Unit {
  put(w, 0::usize, 0);
  put(hist, 0::usize, 0);
  let mut i: usize = 0::usize;
  let mut applied: usize = 0::usize;
  while<8> i < n {
    let cur = lane(w, 0::usize);
    let cp_lane = match is_boundary(i, log2k) { true -> i >> log2k     false -> ncp };
    put(cp, cp_lane, cur);
    let t = lane(truths, i);
    let nxt = step1(cur, 1, t, lr);
    let apply = i != skip_idx;
    let chosen = match apply { true -> nxt     false -> cur };
    put(w, 0::usize, chosen);
    put(hist, i + 1::usize, chosen);
    mut applied with match apply { true -> applied + 1::usize     false -> applied };
    mut i with i + 1::usize;
  }
  put(stats, 0::usize, lane(w, 0::usize));
  put(stats, 1::usize, applied::Int);
}

// RESUME from checkpoint `cp[j]` (the sparse durable word) and replay steps
// `p..limit` WITHOUT a skip — the RESUME LAW: `cp[j]` + replay reproduces the
// original suffix bit-exactly (replay is exact by DV). Reconstructs any `W_m` for
// the checkpoint-spaced bisection without ever recording the full trajectory. The
// while<8> bound is the whole schedule.
fn replay_from_cp(w: Region, truths: Region, cp: Region, j: usize, p: usize, limit: usize, lr: Int) -> Unit {
  put(w, 0::usize, lane(cp, j));
  let mut i: usize = p;
  while<8> i < limit {
    let cur = lane(w, 0::usize);
    let t = lane(truths, i);
    let nxt = step1(cur, 1, t, lr);
    put(w, 0::usize, nxt);
    mut i with i + 1::usize;
  }
}

// UNLEARN sample `u`: resume from `cp[⌊u/K⌋]` (the checkpoint STRICTLY BEFORE u —
// step `p = (u>>log2K)<<log2K < u`) and replay steps `p..N` with u SKIPPED. The
// checkpoint-resumed retrain; the skip obeys the store-never-in-a-match-arm law
// (the applied update is the match-CHOSEN value). Counts applied updates
// DYNAMICALLY (= N−p−1). Writes `out[0] = final W`, `out[1] = applied`,
// `out[2] = resume step p`. Deterministic — same inputs ⇒ same three words. The
// while<8> bound is the schedule length.
fn unlearn(w: Region, truths: Region, cp: Region, out: Region, u: usize, log2k: usize, n: usize, lr: Int) -> Unit {
  let j = resume_cp(u, log2k);
  let p = resume_step(u, log2k);
  put(w, 0::usize, lane(cp, j));
  let mut i: usize = p;
  let mut applied: usize = 0::usize;
  while<8> i < n {
    let cur = lane(w, 0::usize);
    let t = lane(truths, i);
    let nxt = step1(cur, 1, t, lr);
    let apply = i != u;
    let chosen = match apply { true -> nxt     false -> cur };
    put(w, 0::usize, chosen);
    mut applied with match apply { true -> applied + 1::usize     false -> applied };
    mut i with i + 1::usize;
  }
  put(out, 0::usize, lane(w, 0::usize));
  put(out, 1::usize, applied::Int);
  put(out, 2::usize, p::Int);
}

// CHECKPOINT-SPACED BISECTION (BIS-3): bisect the influence ONSET — `lo`/`hi` over
// step indices (invariant equal at `lo`, differ at `hi`), each midpoint `m`
// reconstructing the WITH-u `W_m` by RESUMING from the nearest checkpoint ≤ step m
// (`j = m>>log2K`, `pp = j<<log2K`; `replay_from_cp` replays `m − pp = m mod K ≤
// K−1` steps, NEVER from step 0) and bit-comparing against the recorded WITHOUT-u
// `ref[m]`. Accumulates the closed-form replay cost (Σ of the per-probe `m mod K`).
// Writes `out[0] = first-diff index (= u+1)`, `out[1] = replays (= ⌈log2 N⌉)`,
// `out[2] = total replay steps`. The while<4> bound is ⌈log2 N⌉+1 (the interval
// N=8 halves 8→4→2→1 in exactly 3 steps; the +1 the honest margin). Deterministic.
fn bisect_cp(ref: Region, w: Region, truths: Region, cp: Region, out: Region, n: usize, lr: Int, log2k: usize) -> Unit {
  let mut lo: usize = 0::usize;
  let mut hi: usize = n;
  let mut replays: usize = 0::usize;
  let mut rsteps: usize = 0::usize;
  while<4> hi - lo > 1::usize {
    let m = (lo + hi) >> 1::usize;
    let j = m >> log2k;
    let pp = j << log2k;
    replay_from_cp(w, truths, cp, j, pp, m, lr);
    let wm = lane(w, 0::usize);
    let refm = lane(ref, m);
    let differ = wm != refm;
    mut replays with replays + 1::usize;
    mut rsteps with rsteps + (m - pp);
    mut lo with match differ { true -> lo     false -> m };
    mut hi with match differ { true -> m      false -> hi };
  }
  put(out, 0::usize, hi::Int);
  put(out, 1::usize, replays::Int);
  put(out, 2::usize, rsteps::Int);
}
