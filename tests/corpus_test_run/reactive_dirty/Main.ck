// reactive_dirty — the UI reactivity stone: Svelte-4-without-the-`$` as a
// COMPILE-TIME graph, hand-desugared to pure CkLang (plan_ui_reactivity.md
// §3/§4) with ZERO actor machinery and ZERO runtime dependency tracking —
// the `messaging` stone's discipline (a ring, a codec, a drain, `match`
// dispatch) carrying the reactivity law instead of the transport law.
//
// THE THESIS (plan_ui_reactivity.md §0): reactivity is resolved at compile
// time. Every handler has a manifest WRITE-SET (the fields its mutations
// name); every derived value and every view binding has a manifest READ-SET;
// their intersections are constants. So a handler ends by running a FIXED,
// pre-computed patch plan — there is no runtime discovery of "what changed",
// no dirty flags that survive a dispatch, no VDOM, no observer lists.
//
// THE COMPONENT, hand-desugared (the gates' form; the `view`/`reactive`
// sugar emits exactly this):
//   state    count, seen                      (actor-scope `let mut` analogs)
//   reactive doubled = count * 2              (reads {count})
//   view     node1 {count}   — reads {count}
//            node2 {doubled} — reads {count} (through doubled)
//            node3 {seen}    — reads {seen}
//   handlers Inc      writes {count} → TABLE P: recompute doubled,
//                                               patch node1, patch node2
//            Touch(v) writes {seen}  → TABLE P: patch node3
// The Table-P rows are the generated tails of `on_inc` / `on_touch` below —
// constants in code shape, exactly what the sugar will emit.
//
// THE STATE REGION (the dummy_supervisor by-hand precedent — the actor
// region before the actor sugar exists; mmap zero-fills):
//   @0  count        @8  seen
//   @16 slot_n1      @24 slot_n2      @32 slot_n3     (bound-value slots —
//        the rendered value each view node currently shows)
//   @40 rc_doubled   (recompute counter — meta-stream analog)
//   @48 p1  @56 p2  @64 p3            (per-node patch counters)
//
// THE WIRE: a Mailbox ring of two-word (tag, payload) envelopes — tag 0 =
// Inc, tag 1 = Touch(v) — filled as a burst, drained FIFO (`while<8>` over
// `Mailbox::len`), the send-is-enqueue / drain-is-dispatch shape of
// plan_actor_state §4 with the scheduler removed.
//
// THE PROOF. Burst: Inc, Inc, Touch(2), Inc, Touch(2). Final state must be
// count=3, doubled=6, seen=2 — and the COUNTERS prove patch precision:
//   rc_doubled == 3  (recomputed once per Inc, never by Touch)
//   p1 == 3, p2 == 3 (Inc's plan touched exactly nodes 1+2, each value new)
//   p3 == 1          (Touch's plan touched exactly node 3; the SECOND
//                     Touch(2) re-rendered to the SAME bytes and was skipped
//                     by the byte-equality check — plan_ui_reactivity §3's
//                     one runtime check, O(slot), not O(tree))
// Any over-render (Touch patching node1, Inc patching node3) or
// under-render lands on a wrong counter → a distinct non-42 exit (10..17).
// Exit 42 iff all eight checks hold. Gated by
// `ck_driver/tests/reactive_dirty_run.rs` (exit 42, freestanding).

mod Main

// ── the state region accessors ────────────────────────────────────────────

fn sget(s: Region, o: Int) -> Int = Floor::load::<Int>(Floor::address_at(s, o::usize))

fn sset(s: Region, o: Int, v: Int) -> Unit = Floor::store::<Int>(Floor::address_at(s, o::usize), v)

// ── the patch op (plan_ui_reactivity §4's `Ui::patch_*`, stone-sized) ─────
//
// Render `v` into the node's bound-value slot UNLESS the slot already holds
// it — the byte-equality skip. On change: over-write the slot, count the
// patch (the stone's stand-in for the NodePatch send). Returns 1 if patched,
// 0 if skipped (the Ring dummy-word shape; callers discard it).
fn patch(s: Region, slot: Int, counter: Int, v: Int) -> Int {
  let cur = sget(s, slot);
  match cur == v {
    true  -> 0
    false -> {
      sset(s, slot, v);
      sset(s, counter, sget(s, counter) + 1);
      1
    }
  }
}

// ── the handlers: user body + GENERATED Table-P tail ──────────────────────

// receive<Inc>: write-set {count}. Tail (constant, from the graph):
// recompute `doubled` (reads {count}), patch node1 ({count}) and node2
// ({doubled}). Node3 is NOT in the plan — Inc can never touch it.
fn on_inc(s: Region) -> Int {
  let c = sget(s, 0) + 1;
  sset(s, 0, c);                       // the user's mutation: count
  // ── generated tail: Table P row for Inc ──
  let d = c * 2;                       // reactive doubled, recomputed
  sset(s, 40, sget(s, 40) + 1);        // rc_doubled += 1 (the meta event)
  patch(s, 16, 48, c);                 // node1 ← count
  patch(s, 24, 56, d)                  // node2 ← doubled
}

// receive<Touch>: write-set {seen}. Tail: patch node3 ({seen}) — nodes 1+2
// and `doubled` are NOT in the plan.
fn on_touch(s: Region, v: Int) -> Int {
  sset(s, 8, v);                       // the user's mutation: seen
  // ── generated tail: Table P row for Touch ──
  patch(s, 32, 64, v)                  // node3 ← seen
}

// ── the drain: FIFO dispatch on the message tag (the messaging codec) ─────

fn dispatch(s: Region, tag: Int, payload: Int) -> Int {
  match tag == 0 {
    true  -> on_inc(s)
    false -> on_touch(s, payload)
  }
}

fn drain(req: Region, s: Region) -> Unit {
  while<8> Mailbox::len(req) > 0 {
    let tag = Mailbox::peek(req, 0);
    let pay = Mailbox::peek(req, 1);
    Mailbox::consume(req);
    dispatch(s, tag, pay);
  }
}

// ── the verdict fold (distinct exits, the route_parse discipline) ─────────

fn verdict(ok1: Int, ok2: Int, ok3: Int, ok4: Int, ok5: Int, ok6: Int, ok7: Int, ok8: Int) -> Int {
  match ok1 == 0 { true -> 10 false ->
  match ok2 == 0 { true -> 11 false ->
  match ok3 == 0 { true -> 12 false ->
  match ok4 == 0 { true -> 13 false ->
  match ok5 == 0 { true -> 14 false ->
  match ok6 == 0 { true -> 15 false ->
  match ok7 == 0 { true -> 16 false ->
  match ok8 == 0 { true -> 17 false -> 42 } } } } } } } }
}

fn main() -> Int {
  let req = Mailbox::install_raw(8, 16);
  let s = Alloc::os_acquire(128::usize);

  // The burst: Inc, Inc, Touch(2), Inc, Touch(2) — enqueued up front (the
  // ring buffers it), drained FIFO below. The second Touch(2) is the
  // equality-skip probe: same value, so node3 must NOT re-patch.
  Mailbox::enqueue2(req, 0, 0);
  Mailbox::enqueue2(req, 0, 0);
  Mailbox::enqueue2(req, 1, 2);
  Mailbox::enqueue2(req, 0, 0);
  Mailbox::enqueue2(req, 1, 2);

  drain(req, s);

  // Final values…
  let ok1: Int = match sget(s, 0) == 3 { true -> 1  false -> 0 };    // count
  let ok2: Int = match sget(s, 16) == 3 { true -> 1  false -> 0 };   // node1 shows count
  let ok3: Int = match sget(s, 24) == 6 { true -> 1  false -> 0 };   // node2 shows doubled
  let ok4: Int = match (sget(s, 8) == 2) && (sget(s, 32) == 2) { true -> 1  false -> 0 };  // seen + node3

  // …and patch PRECISION: exactly the graph's counts, nothing more or less.
  let ok5: Int = match sget(s, 40) == 3 { true -> 1  false -> 0 };   // doubled recomputed per Inc only
  let ok6: Int = match sget(s, 48) == 3 { true -> 1  false -> 0 };   // node1 patched by each Inc only
  let ok7: Int = match sget(s, 56) == 3 { true -> 1  false -> 0 };   // node2 patched by each Inc only
  let ok8: Int = match sget(s, 64) == 1 { true -> 1  false -> 0 };   // node3: once — the skip held

  verdict(ok1, ok2, ok3, ok4, ok5, ok6, ok7, ok8)
}
