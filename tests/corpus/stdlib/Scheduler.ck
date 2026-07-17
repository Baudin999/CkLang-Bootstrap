// Scheduler — impl: the KERNEL in PURE CkLang (MA3c-2b, plan row 14c). Public
// surface + prose in Scheduler.ckh. Canonical: decisions-scheduler-model.md
// §"The scheduler is an actor" — the kernel POLICY (drain order, run-to-
// completion, the per-dispatch arena reset, the park, drain-exit) is ordinary
// CkLang in `step` and its helpers; the ONE thing CkLang deliberately cannot
// spell is the kernel cycle's UNBOUNDED BACK-EDGE (bounded-everything: every
// surface loop declares its bound; indefinite execution lives in exactly one
// place — here), so this unit declares the ONE sanctioned floor leaf:
//
//   cycle(ctx)  →  a Floor-IR loop head with NO bound guard whose body is one
//                  Call(Scheduler::step, [ctx]) plus the LC10 post-call raise
//                  check, branching back while step returns 1 and out on 0
//                  (the drain-exit word). Pass-lowered at the call site
//                  (`ck_lower::lower::scheduler_lower` — the
//                  Supervisor::dispatch special-form precedent). ISA 22 → 23,
//                  DELIBERATE (floor_isa.rs re-pinned; stdlib.md §2 rowed).
//
// NOTHING SPINS: the back-edge re-enters `step`, and `step` PARKS the kernel
// (`Time::sleep` of `Clock::next_due`) whenever no message is queued — a 0
// wait means due work (loop without sleeping, that is not a spin), and no
// queued work + no live registration is the drain-exit. A park wait beyond
// `Time::sleep`'s sub-second bootstrap domain sleeps ONE clamped chunk and
// lets the cycle re-check the deadline (the Time.ck `-EINTR` re-check
// precedent) — never a widened sleep, never a burn.
//
// THE PER-DISPATCH ARENA RESET (the locked law, §"Per-dispatch arena reset"):
// at the END of each dispatch the actor's arena cursor rewinds to the
// POST-STATE WATERMARK (state below, per-message transients above; the MA3c-2a
// init's cursor value). The lifetime PEAK is folded into ctx word [40] before
// each rewind and written back at exit (`finish`, in run's `defer` — BOTH
// exits), so `Supervisor.ck`'s teardown still reads the measured high water
// off the cursor: a long-lived actor's footprint is state + ONE dispatch's
// transients, never the sum over its lifetime. On a handler crash the raise
// cell is already pending — the post-dispatch check breaks out BEFORE the
// rewind (the reset never masks the pending cell) and the defer'd `finish`
// still folds the peak.
//
// THE ENVELOPE (bootstrap-honest): a message is the (tag, payload) pair in
// ONE two-word Mailbox slot (`Mailbox::peek`/`consume`); the kernel copies
// both words BY VALUE into the two ENVELOPE WORDS at [watermark, watermark+16)
// of the actor's region, then `Supervisor::dispatch`es the compiler-built
// no-arg ROUTER, which reads them back and CallIndirects the tag's handler
// under the MA3c-1 two-word ABI. The envelope words sit AT the watermark —
// per-dispatch scratch by construction: consumed before the handler runs,
// legitimately overwritten by its first arena carve.
//
// ctx — ONE os_acquire'd region packed by `run`, released by `finish`. Each
// stored `Region` is a TWO-WORD value (`offset` then `size`) persisted through
// two adjacent 1-word `store::<usize>` slots and reconstructed at load: a
// 1-word `store::<Region>` would silently persist a frame pointer (`Alloc`'s
// `write<R>` is the eventual typed home — plan_handles.md):
//   word 0 (offset  0): the actor's arena region base — Region.offset
//   word 1 (offset  8): the actor's arena region size  — Region.size
//   word 2 (offset 16): the actor's mailbox ring base  — Region.offset
//   word 3 (offset 24): the actor's mailbox ring size  — Region.size
//   word 4 (offset 32): the clock (the timer table)    — Region.offset
//   word 5 (offset 40): the clock (the timer table)    — Region.size
//   word 6 (offset 48): the router address (compiler-built, driver-settled)
//   word 7 (offset 56): the post-state watermark (the reset target)
//   word 8 (offset 64): the lifetime cursor peak (the high-water fold)

mod Scheduler

trait Error { hint: String }

data SchedulerMisuse composes Error {
  UnknownTag
}

// THE ONE SANCTIONED UNBOUNDED BACK-EDGE (see the unit header). Everything
// the cycle repeats is `step` — ordinary CkLang.
fn cycle(ctx: Region) -> Unit = intrinsic

// Persist a two-word `Region` value (`offset` then `size`) into two adjacent
// 1-word slots of `r` at [at, at+8) — the lawful spelling for a multi-word
// value through the 1-word `store` leaf (a bare `store::<Region>` would
// silently persist a frame pointer). `Alloc::write<R>` is the eventual typed
// home (plan_handles.md).
fn store_region(r: Region, at: usize, value: Region) -> Unit {
  Floor::store::<usize>(Floor::handle_at(r, at), value.offset);
  Floor::store::<usize>(Floor::handle_at(r, at + 8), value.size);
}

// Reconstruct the two-word `Region` persisted at [at, at+8) of `r` — the load
// half of `store_region`.
fn load_region(r: Region, at: usize) -> Region =
  Region { offset: Floor::load::<usize>(Floor::handle_at(r, at)), size: Floor::load::<usize>(Floor::handle_at(r, at + 8)) }

// Run the kernel for one actor: pack the ctx, apply the spawn-end reset
// (spawn is the zeroth dispatch — its transients reclaim here, its peak is
// the fold's seed), register the exit fold (`defer` — both exits), and enter
// the cycle. The compiler calls this from the actor's behavior wrapper after
// the spawn body returns; `router` is the compiler-built dispatch router's
// address (an opaque Int handle, the Supervisor::run behavior precedent).
fn run(region: Region, mb: Region, clock: Region, router: Int, watermark: Int) -> Unit {
  let ctx = Alloc::os_acquire(72::<usize>);
  store_region(ctx, 0::<usize>, region);
  store_region(ctx, 16::<usize>, mb);
  store_region(ctx, 32::<usize>, clock);
  Floor::store::<Int>(Floor::handle_at(ctx, 48::<usize>), router);
  Floor::store::<Int>(Floor::handle_at(ctx, 56::<usize>), watermark);
  let entry_cursor = Floor::load::<Int>(Floor::handle_at(region, 0::<usize>));
  Floor::store::<Int>(Floor::handle_at(ctx, 64::<usize>), entry_cursor);
  Floor::store::<Int>(Floor::handle_at(region, 0::<usize>), watermark);
  defer finish(region, ctx);
  cycle(ctx);
}

// ONE kernel step — the cycle's whole body, run to its own return: drain the
// mailbox (every queued message dispatched run-to-completion, each followed
// by the arena rewind), deliver newly due ticks, then park / continue /
// drain-exit. Returns 1 = go around, 0 = drain-exit.
fn step(ctx: Region) -> Int {
  drain(ctx);
  let clock = load_region(ctx, 32::<usize>);
  Clock::check_due(clock, Time::now());
  let mb = load_region(ctx, 16::<usize>);
  let queued = Mailbox::len(mb);
  let live = Clock::active(clock);
  park_if_idle(clock, queued, live);
  verdict(queued, live)
}

// Drain the mailbox FIFO, probe-then-take (the Mailbox.ck law). The bound is
// the ring's capacity — the most one drain can find; new work arrives only
// through the cycle (`check_due` runs between drains), never mid-loop.
fn drain(ctx: Region) -> Int {
  let mb = load_region(ctx, 16::<usize>);
  while<8> Mailbox::len(mb) > 0 {
    dispatch_one(ctx);
  }
  0
}

// Dispatch ONE message run-to-completion: take the (tag, payload) envelope by
// value, stage it in the envelope words at the watermark, dispatch the router
// (which routes tag → handler under the two-word ABI), fold the cursor peak,
// then the LOCKED per-dispatch reset — cursor back to the watermark. A raise
// inside the handler is pending at the dispatch's own post-call check, which
// breaks out here BEFORE the fold + rewind (the reset never masks the cell);
// the whole-arena reclaim then rides the actor teardown.
fn dispatch_one(ctx: Region) -> Int {
  let region = load_region(ctx, 0::<usize>);
  let mb = load_region(ctx, 16::<usize>);
  let wm = Floor::load::<Int>(Floor::handle_at(ctx, 56::<usize>));
  let tag = Mailbox::peek(mb, 0);
  let payload = Mailbox::peek(mb, 1);
  Mailbox::consume(mb);
  Floor::store::<Int>(Floor::handle_at(region, wm::<usize>), tag);
  Floor::store::<Int>(Floor::handle_at(region, wm + 8::<usize>), payload);
  let router = Floor::load::<Int>(Floor::handle_at(ctx, 48::<usize>));
  Supervisor::dispatch(router);
  note_peak(region, ctx);
  Floor::store::<Int>(Floor::handle_at(region, 0::<usize>), wm);
  0
}

// Fold the current cursor into the lifetime peak (ctx word 40) — the
// high-water truth the reset would otherwise erase.
fn note_peak(region: Region, ctx: Region) -> Int {
  let cur = Floor::load::<Int>(Floor::handle_at(region, 0::<usize>));
  let peak = Floor::load::<Int>(Floor::handle_at(ctx, 64::<usize>));
  match cur > peak {
    true  -> record_peak(ctx, cur)
    false -> 0
  }
}

// Write a new lifetime peak (split out so the store sits in an arm as an op,
// never a may-raise call — the Clock.ck take_best shape).
fn record_peak(ctx: Region, cur: Int) -> Int {
  Floor::store::<Int>(Floor::handle_at(ctx, 64::<usize>), cur);
  0
}

// Park exactly when nothing is queued but a registration is live, via the
// while<1> one-pass conditional (the Clock.ck fire_entry precedent — a
// may-raise call cannot sit in a match arm; a loop-body statement is
// sanctioned). The wait is `Clock::next_due` clamped to Time::sleep's
// sub-second bootstrap domain: a longer wait sleeps ONE chunk and the cycle
// re-checks the deadline — chunking rides the cycle itself, bounded here.
fn park_if_idle(clock: Region, queued: Int, live: Int) -> Int {
  let gate = Alloc::os_acquire(64::<usize>);
  Floor::store::<Int>(Floor::handle_at(gate, 0::<usize>), should_park(queued, live));
  while<1> Floor::load::<Int>(Floor::handle_at(gate, 0::<usize>)) == 1 {
    Time::sleep(chunk(Clock::next_due(clock, Time::now())));
    Floor::store::<Int>(Floor::handle_at(gate, 0::<usize>), 0);
  }
  Alloc::os_release(gate);
  0
}

// 1 = park (no queued work, but a live registration will tick), 0 = don't
// (queued work loops straight around; nothing live is the drain-exit's).
fn should_park(queued: Int, live: Int) -> Int {
  match queued > 0 {
    true  -> 0
    false -> match live > 0 {
      true  -> 1
      false -> 0
    }
  }
}

// The step's continue/exit word: 1 while work is queued or a registration is
// live; 0 = drain-exit (no message queued AND nothing registered — no message
// can ever arrive again; the counter case).
fn verdict(queued: Int, live: Int) -> Int {
  match queued > 0 {
    true  -> 1
    false -> match live > 0 {
      true  -> 1
      false -> 0
    }
  }
}

// Clamp a park wait to Time::sleep's sub-second bootstrap domain (the
// sec/nsec split needs `/`, which does not lower yet): a longer wait sleeps
// 999999999 ns and the NEXT cycle re-computes the remaining wait — never a
// silent widened sleep, never a spin (each pass parks the full chunk).
fn chunk(ns: Int) -> Int {
  match ns > 999999999 {
    true  -> 999999999
    false -> ns
  }
}

// The exit fold, registered in run's `defer` so BOTH exits (drain-exit and a
// handler crash) run it: write the lifetime peak back into the cursor —
// `Supervisor.ck`'s teardown reads the high water off the cursor, and the
// per-dispatch rewinds would otherwise under-report it — and release the ctx.
fn finish(region: Region, ctx: Region) -> Int {
  let cur = Floor::load::<Int>(Floor::handle_at(region, 0::<usize>));
  let peak = Floor::load::<Int>(Floor::handle_at(ctx, 64::<usize>));
  Floor::store::<Int>(Floor::handle_at(region, 0::<usize>), larger(cur, peak));
  Alloc::os_release(ctx);
  0
}

// The two-word max — the peak fold's comparator.
fn larger(a: Int, b: Int) -> Int {
  match a < b {
    true  -> b
    false -> a
  }
}

// The router's unknown-tag arm: a tag no receive slot declares is a corrupt
// or mis-registered envelope — RAISE (errors at the core), never a silent
// drop. Called by the compiler-built router's else branch.
fn bad_tag(tag: Int) -> Int {
  Panic::raise(SchedulerMisuse::UnknownTag, "a message envelope carried a dispatch tag no receive slot of this actor declares; the bootstrap spelling hand-stamps the slot tag at the Clock::register2 site — pass the target slot's 0-based declaration index (MA3c-3's send lowering stamps it statically)")
}
