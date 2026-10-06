// Iso — impl: the shared region accessors, the verdict atoms, the PURE
// hard-routing arithmetic, and the memory kernel that TRAINS a two-partition
// model under a class-tagged schedule, hard-routing each sample's update to ONLY
// its class's partition (the other partition never addressed — the construction
// the sentinel later PROVES). Public surface + the model/routing/ISO/results
// prose in Iso.ckh. `put`/`lane` are the cross-module memory doorway that makes
// the kernel test-reachable (the per-module memory wall, plan_training.md §6.5);
// `step1` is the PURE training step (the tensor_train recipe collapsed to one
// scalar weight — it REUSES `Tensor::err_of`/`dloss`/`grad_w`/`sgd_step`, no new
// arithmetic). One law, two call sites (Main + Probes).

mod Iso

fn put(r: Region, i: usize, v: Int) -> Unit = Floor::store::<Int>(Floor::address_at(r, i * 8::usize), v)

fn lane(r: Region, i: usize) -> Int = Floor::load::<Int>(Floor::address_at(r, i * 8::usize))

fn bad(got: Int, want: Int, code: Int) -> Int {
  match got == want {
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

// ── The PURE hard-routing arithmetic (no memory) — natively test fn-provable ───

// THE HARD-ROUTING FOLD: the class tag (A = 0, B = 1) chooses a partition's base
// LANE. A pure scalar fold — the caller stores UNCONDITIONALLY to this fold-chosen
// lane, so the OTHER partition is never addressed (isolation by construction, the
// store-never-in-a-match-arm law: the lane is a match-CHOSEN VALUE).
fn route_base(tag: Int, a_base: usize, b_base: usize) -> usize =
  match tag == 0 { true -> a_base     false -> b_base }

// The per-class TRUTH pick: class A trains toward `ta`, class B toward `tb`.
fn route_truth(tag: Int, ta: Int, tb: Int) -> Int =
  match tag == 0 { true -> ta         false -> tb }

// Is this sample class A (tag 0)? The counting predicate.
fn is_class_a(tag: Int) -> Bool = tag == 0

// ONE training step of the schedule, PURE: `pred = w·x`, `err = pred − truth`,
// `dw = 2·err·x`, `w := w − (dw >> lr_shift)`. The tensor_train recipe over a
// SINGLE scalar weight — a length-1 `dot` is just `w·x`, so the Region loop
// collapses and the step is the four PURE `Tensor` cores composed. REUSES
// `Tensor::err_of`/`dloss`/`grad_w`/`sgd_step`, no new arithmetic.
fn step1(w: Int, x: Int, truth: Int, lr_shift: Int) -> Int {
  let pred = w * x;
  let err = Tensor::err_of(pred, truth);
  let dy = Tensor::dloss(err);
  let dw = Tensor::grad_w(dy, x);
  Tensor::sgd_step(w, dw, lr_shift)
}

// Fill the `n` tag lanes of `t` with `v` — a single-class schedule (all 0 for
// class A, all 1 for class B). The interleaved schedule is loaded at the call site.
fn fill_tags(t: Region, n: usize, v: Int) -> Unit {
  let mut i: usize = 0::usize;
  while<8> i < n {
    put(t, i, v);
    i with mut i + 1::usize;
  }
}

// ── The memory kernel — the hard-routed two-partition training run ─────────────

// RUN ONE CLASS-TAGGED SCHEDULE over the two-partition `model`. For each sample:
// read its tag, ROUTE via `route_base` to `wa_lane` (class A) or `wb_lane` (class
// B), compute `step1` toward that class's target, and STORE BACK to ONLY the
// routed lane — the other partition is never addressed (isolation by
// construction). The store is UNCONDITIONAL to the fold-CHOSEN lane `wlane` (the
// store-never-in-a-match-arm law). Snapshots BOTH partitions after each step into
// `hist_a`/`hist_b` (n+1 lanes: init + one per step — the full interleaved
// trajectory the non-interference invariant reads). Counts applied updates per
// class DYNAMICALLY. Deterministic and replay-exact. The while<8> bound is exactly N.
fn run_schedule(model: Region, wa_lane: usize, wb_lane: usize, tags: Region, n: usize, ta: Int, tb: Int, lr: Int, hist_a: Region, hist_b: Region, stats: Region) -> Unit {
  put(hist_a, 0::usize, lane(model, wa_lane));
  put(hist_b, 0::usize, lane(model, wb_lane));
  let mut i: usize = 0::usize;
  let mut ca: usize = 0::usize;
  let mut cb: usize = 0::usize;
  while<8> i < n {
    let tag = lane(tags, i);
    let wlane = route_base(tag, wa_lane, wb_lane);
    let truth = route_truth(tag, ta, tb);
    let cur = lane(model, wlane);
    let nxt = step1(cur, 1, truth, lr);
    put(model, wlane, nxt);
    put(hist_a, i + 1::usize, lane(model, wa_lane));
    put(hist_b, i + 1::usize, lane(model, wb_lane));
    ca with mut match is_class_a(tag) { true -> ca + 1::usize     false -> ca };
    cb with mut match is_class_a(tag) { true -> cb                false -> cb + 1::usize };
    i with mut i + 1::usize;
  }
  put(stats, 0::usize, ca::Int);
  put(stats, 1::usize, cb::Int);
}
