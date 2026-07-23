// Bis — impl: the shared region accessors, the verdict atoms, the PURE step /
// index arithmetic, and the memory kernels that RECORD a trajectory, SCAN it for
// the divergence bit-event, and BISECT the corrupted schedule to the culprit
// sample. Public surface + the two-trajectory / divergence / bisection prose in
// Bis.ckh. `put`/`lane` are the cross-module memory doorway that makes the
// bisection kernels test-reachable (the per-module memory wall, plan_training.md
// §6.5); `step1` is the PURE training step (the tensor_train recipe collapsed to
// one scalar weight — it REUSES `Tensor::err_of`/`dloss`/`grad_w`/`sgd_step`, no
// new arithmetic, no Region loop needed for a length-1 weight). One law, two call
// sites (Main + Probes).

mod Bis

fn put(r: Region, i: usize, v: Int) -> Unit = Floor::store::<Int>(Floor::address_at(r, i * 8::usize), v)

fn lane(r: Region, i: usize) -> Int = Floor::load::<Int>(Floor::address_at(r, i * 8::usize))

fn bad(got: Int, want: Int, code: Int) -> Int {
  match got == want {
    true  -> 0
    false -> code
  }
}

// The DIVERGENCE atom: 0 when `a` and `b` DIFFER (the bit-event fired), else the
// failure `code`. The mirror of `bad` — it asserts two words are NOT bit-equal
// (the divergence witness, and the persistence-to-the-end witness).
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

// The bisection MIDPOINT: `(lo + hi) >> 1` — the sanctioned shift (no `/`), the
// only arithmetic the loop needs. Pure scalar over `usize`; the whole search is
// this one law plus a compare. `mid(0,8)=4`, `mid(4,8)=6`, `mid(4,6)=5` is the
// exact walk for `N=8`, `c=5` (Bis.ckh's table).
fn mid(lo: usize, hi: usize) -> usize = (lo + hi) >> 1::usize

// ONE training step of the schedule, PURE: `pred = w·x`, `err = pred − truth`,
// `dw = 2·err·x`, `w := w − (dw >> lr_shift)`. The tensor_train recipe over a
// SINGLE scalar weight — a length-1 `dot` is just `w·x`, so the Region loop
// collapses and the step is the four PURE `Tensor` cores composed. `test
// fn`-provable directly; run_schedule applies it per sample. (A length-1 Region
// kernel — `Tensor::dot`/`backward_dot`/`sgd_update` — computes the identical
// word, proved by Probes' `single_step_matches_region_kernels` bridge.)
fn step1(w: Int, x: Int, truth: Int, lr_shift: Int) -> Int {
  let pred = w * x;
  let err = Tensor::err_of(pred, truth);
  let dy = Tensor::dloss(err);
  let dw = Tensor::grad_w(dy, x);
  Tensor::sgd_step(w, dw, lr_shift)
}

// The divergence-scan FOLD, pure: track the FIRST index at which the two
// histories differ. `found` seeds at `sentinel` (= N+1, "not yet"); the first
// `differ` latches `cur` and every later step keeps it (first-diff-wins, the
// `first`-fold shape over indices). A monotonic predicate (equal through c, differ
// after) makes the latched value exactly `c+1`. Pure scalar — `scan_diff` applies
// it per lane.
fn keep_first_diff(found: usize, cur: usize, differ: Bool, sentinel: usize) -> usize {
  match found == sentinel {
    true  -> match differ { true -> cur     false -> sentinel }
    false -> found
  }
}

// ── The memory kernels — record, scan, replay, bisect ─────────────────────────

// RUN ONE SCHEDULE into `hist`. Seed `W_0 = 0`, record it at lane 0, then apply
// `upto` samples (each `x = 1`, `truth = truth_clean`) recording `W_{i+1}` at lane
// `i+1`. The CORRUPTION is one sample: at `i == corrupt_idx` the truth is
// `corrupt_truth` instead (a wrong label). Passing `corrupt_idx = N` (out of the
// `0..N` step range) runs the CLEAN schedule. The while<8> bound is exactly the
// schedule length N = 8. Deterministic and replay-exact: same init (W=0), same
// samples ⇒ same words, to the bit (DV).
fn run_schedule(w: Region, hist: Region, truth_clean: Int, corrupt_idx: usize, corrupt_truth: Int, upto: usize, lr_shift: Int) -> Unit {
  put(w, 0::usize, 0);
  put(hist, 0::usize, 0);
  let mut i: usize = 0::usize;
  while<8> i < upto {
    let cur = lane(w, 0::usize);
    let truth = match i == corrupt_idx { true -> corrupt_truth     false -> truth_clean };
    let nxt = step1(cur, 1, truth, lr_shift);
    put(w, 0::usize, nxt);
    put(hist, i + 1::usize, nxt);
    i with mut i + 1::usize;
  }
}

// SCAN two recorded histories for the first differing lane — the divergence
// bit-event. Returns the first index `m` where `a[m] != b[m]`, or `sentinel`
// (= N+1) if they are identical. A thin `while<9>` fold over the pure
// `keep_first_diff`; `n1 = N+1 = 9` lanes walked. Reads only.
fn scan_diff(a: Region, b: Region, n1: usize, sentinel: usize) -> usize {
  let mut i: usize = 0::usize;
  let mut found: usize = sentinel;
  while<9> i < n1 {
    let av = lane(a, i);
    let bv = lane(b, i);
    let differ = av != bv;
    found with mut keep_first_diff(found, i, differ, sentinel);
    i with mut i + 1::usize;
  }
  found
}

// ONE bisection PROBE: REPLAY the corrupted schedule from step 0 to midpoint `m`
// (fresh `w`, seeded W=0 by run_schedule — replay is exact by DV), then bit-compare
// the replayed `W_m` (`scratch[m]`) against the CLEAN run's RECORDED `W_m`
// (`clean_hist[m]`). Returns `true` when they DIFFER (⇒ the culprit is at or below
// `m`), `false` when equal (⇒ the culprit is above `m`). The known-good-reference
// regime: we compare against a recorded clean history, not a re-derived one.
fn probe_diff(clean_hist: Region, w: Region, scratch: Region, truth_clean: Int, corrupt_idx: usize, corrupt_truth: Int, lr_shift: Int, m: usize) -> Bool {
  run_schedule(w, scratch, truth_clean, corrupt_idx, corrupt_truth, m, lr_shift);
  let replayed = lane(scratch, m);
  let clean_m = lane(clean_hist, m);
  replayed != clean_m
}

// THE BISECTION LOOP, in CkLang: `lo`/`hi` over step indices, invariant
// `clean == corrupted at lo` and `differ at hi`. Each iteration probes the
// midpoint (a from-zero replay), then halves the interval toward the culprit. It
// CONVERGES to `lo == c` (the corrupted sample). The while<4> bound is
// `⌈log2 N⌉ + 1 = 4`: the interval width N=8 halves 8→4→2→1 in EXACTLY 3 = ⌈log2 8⌉
// iterations (independent of `c`, because N is a power of two); the `+1` is the
// honest safety margin over that closed-form horizon, never reached. Writes
// `out[0] = c` (culprit), `out[1] = replays` (= 3), `out[2] = steps` (= Σ midpoints
// = 15, the closed-form replay cost). Determinism: same inputs ⇒ same three words,
// to the bit (Probes runs it twice).
fn bisect(clean_hist: Region, w: Region, scratch: Region, out: Region, truth_clean: Int, corrupt_idx: usize, corrupt_truth: Int, lr_shift: Int, n: usize) -> Unit {
  let mut lo: usize = 0::usize;
  let mut hi: usize = n;
  let mut replays: usize = 0::usize;
  let mut steps: usize = 0::usize;
  while<4> hi - lo > 1::usize {
    let m = mid(lo, hi);
    let differ = probe_diff(clean_hist, w, scratch, truth_clean, corrupt_idx, corrupt_truth, lr_shift, m);
    replays with mut replays + 1::usize;
    steps with mut steps + m;
    lo with mut match differ { true -> lo     false -> m };
    hi with mut match differ { true -> m      false -> hi };
  }
  put(out, 0::usize, lo::Int);
  put(out, 1::usize, replays::Int);
  put(out, 2::usize, steps::Int);
}
