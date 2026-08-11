// browser_emit — the browser-seat stone: the OWNER RULING of 2026-07-23
// ("Test the HTML and the reactivity through a browser… if we are reactive
// over http, we can be reactive over Udp when native") made machine-checkable
// TODAY. The browser seat's wire format is bytes — a full HTML page for the
// initial render, an HTMX-style fragment for a patch — so its serializer is
// provable NOW, in pure CkLang, with zero actors, zero networking, zero new
// floor surface: build the Counter component's node table (the
// plan_ui_html.md §4 worked example, flat-region spelling), run the
// hand-desugared reactive tail (the reactive_dirty law) to fill the
// bound-value slots, then EMIT and assert BYTE-FOR-BYTE:
//
//   page     — the whole component serialized in document order:
//              <div class="counter"><button><span id="ck-0-2">3</span>
//               x 2 = <span id="ck-0-4">6</span></button></div>
//   fragment — the Inc handler's Table-P patch set serialized as the
//              multi-fragment patch response (the hx-swap-oob shape):
//              <span id="ck-0-2">3</span><span id="ck-0-4">6</span>
//
// The SAME bytes are what the browser_counter gate serves over the ratified
// plan_actor_networking.md wire once the actor slices land — this stone is
// that gate's serializer, not a mock of it. A binding node serializes as
// `<span id="ck-<instance>-<node>">value</span>` (plan_ui_reactivity.md §5a
// — the stable generated patch target; instance 0 here).
//
// DISCIPLINE: the Http.ck cursor-thread idiom (every put_* returns the
// advanced cursor), the RouteParser flat-table + bounded-walk idiom
// (`while<N>`, open-element stack ≤ 12, one-region loads in dense bodies),
// the Ring.ck Int-dummy convention where a match arm calls. Bound values in
// this stone are single digits (≤ 9, guarded); the general itoa is
// Json::put_int over the Floor::udiv/urem leaves (networking P11), not
// re-proven here.
//
// NODE TABLE (7 words = 56 bytes per node, `idx * 56`):
//   w0 kind    — 0 element, 1 text, 2 binding
//   w1 off     — span offset into the POOL (element: tag; text: run)
//   w2 len     — span length
//   w3 parent  — parent node index, -1 root
//   w4 coff    — class-value span offset in the pool (elements; 0 none)
//   w5 clen    — class-value span length (0 none)
//   w6 slot    — binding: the bound-value slot offset in the state region
// Pool: "divcounterbutton x 2 = " — div@0/3, counter@3/7, button@10/6,
// text@16/7. Nodes: 0 div(class counter) · 1 button · 2 binding(count) ·
// 3 text · 4 binding(doubled) — parents -1,0,1,1,1.
//
// THE PROOF: three `Inc`s through the hand-desugared handler (count=3,
// doubled=6 in the slots), emit page + fragment, compare both against the
// expected literals byte-for-byte. Exit 42 iff both match (10 = page
// mismatch, 11 = fragment mismatch). Gated by
// `ck_driver/tests/browser_emit_run.rs` (exit 42, freestanding).

mod Main

// ── region word accessors (the reactive_dirty spelling) ───────────────────

fn sget(s: Region, o: Int) -> Int = Floor::load::<Int>(Floor::address_at(s, o::usize))

fn sset(s: Region, o: Int, v: Int) -> Unit = Floor::store::<Int>(Floor::address_at(s, o::usize), v)

fn byte_at(r: Region, i: Int) -> u8 = Floor::load::<u8>(Floor::address_at(r, i::usize))

// ── the cursor-threaded emitters (the Http.ck put_* idiom) ────────────────

// Append one byte; return the advanced cursor.
fn put_byte(dst: Region, at: Int, b: u8) -> Int {
  Floor::store::<u8>(Floor::address_at(dst, at::usize), b);
  at + 1
}

// Append a String's bytes (the annotated-let slot coercion feeds `s`).
fn put_str(dst: Region, at: Int, s: String) -> Int {
  let n = Bytes::str_len(s);
  Bytes::copy(Bytes::of_str(s), dst, at, n);
  at + n
}

// Append `[off, off+len)` of the pool.
fn put_span(pool: Region, dst: Region, at: Int, off: Int, len: Int) -> Int {
  let sub = Alloc::slice(pool, off::usize, len::usize);
  Bytes::copy(sub, dst, at, len);
  at + len
}

// Append one decimal digit for `v` ≤ 9 — the stone's declared bound ('?' on
// overrun, which the byte-for-byte assert would catch; the general itoa is
// Json::put_int over Floor::udiv/urem, networking P11).
fn put_digit(dst: Region, at: Int, v: Int) -> Int {
  let b: Int = match (v >= 0) && (v <= 9) { true -> 48 + v  false -> 63 };
  put_byte(dst, at, b::u8)
}

// ── the node emitters ─────────────────────────────────────────────────────

// `<tag>` / `<tag class="…">` — the open tag of an element node.
fn emit_open(pool: Region, dst: Region, at: Int, toff: Int, tlen: Int, coff: Int, clen: Int) -> Int {
  let a = put_byte(dst, at, 60::u8);
  let b = put_span(pool, dst, a, toff, tlen);
  let c = match clen > 0 {
    true  -> {
      let cl: String = " class=\"";
      let c1 = put_str(dst, b, cl);
      let c2 = put_span(pool, dst, c1, coff, clen);
      put_byte(dst, c2, 34::u8)
    }
    false -> b
  };
  put_byte(dst, c, 62::u8)
}

// `</tag>` — the close tag of the element node at table index `idx`.
fn emit_close(pool: Region, nodes: Region, dst: Region, at: Int, idx: Int) -> Int {
  let toff = nw(nodes, idx, 1);
  let tlen = nw(nodes, idx, 2);
  let a = put_byte(dst, at, 60::u8);
  let b = put_byte(dst, a, 47::u8);
  let c = put_span(pool, dst, b, toff, tlen);
  put_byte(dst, c, 62::u8)
}

// A binding node: `<span id="ck-0-<idx>"><value></span>` — the stable
// generated patch target (plan_ui_reactivity §5a; instance 0). Single-digit
// idx and value are this stone's declared bounds.
fn emit_binding(dst: Region, at: Int, idx: Int, v: Int) -> Int {
  let open: String = "<span id=\"ck-0-";
  let shut: String = "\">";
  let close: String = "</span>";
  let a = put_str(dst, at, open);
  let b = put_digit(dst, a, idx);
  let c = put_str(dst, b, shut);
  let d = put_digit(dst, c, v);
  put_str(dst, d, close)
}

// ── the node table ────────────────────────────────────────────────────────

fn nw(nodes: Region, idx: Int, f: Int) -> Int {
  let o = idx * 56 + f * 8;
  Floor::load::<Int>(Floor::address_at(nodes, o::usize))
}

fn put_node(nodes: Region, idx: Int, kind: Int, off: Int, len: Int, parent: Int, coff: Int, clen: Int, slot: Int) -> Int {
  let b = idx * 56;
  let o1 = b + 8;
  let o2 = b + 16;
  let o3 = b + 24;
  let o4 = b + 32;
  let o5 = b + 40;
  let o6 = b + 48;
  Floor::store::<Int>(Floor::address_at(nodes, b::usize), kind);
  Floor::store::<Int>(Floor::address_at(nodes, o1::usize), off);
  Floor::store::<Int>(Floor::address_at(nodes, o2::usize), len);
  Floor::store::<Int>(Floor::address_at(nodes, o3::usize), parent);
  Floor::store::<Int>(Floor::address_at(nodes, o4::usize), coff);
  Floor::store::<Int>(Floor::address_at(nodes, o5::usize), clen);
  Floor::store::<Int>(Floor::address_at(nodes, o6::usize), slot);
  0
}

// Emit one node at cursor `at` (kind dispatch — Int-armed match of calls,
// the Ring/messaging dispatch shape).
fn emit_node(pool: Region, nodes: Region, s: Region, dst: Region, at: Int, k: Int) -> Int {
  let kind = nw(nodes, k, 0);
  match kind == 0 {
    true  -> emit_open(pool, dst, at, nw(nodes, k, 1), nw(nodes, k, 2), nw(nodes, k, 4), nw(nodes, k, 5))
    false -> match kind == 1 {
      true  -> put_span(pool, dst, at, nw(nodes, k, 1), nw(nodes, k, 2))
      false -> emit_binding(dst, at, k, sget(s, nw(nodes, k, 6)))
    }
  }
}

// ── the page walk: document order + an open-element stack (depth ≤ 12) ────
//
// Before each node, close open elements until the stack top is the node's
// parent; elements push after their open tag; at the end, close the rest.
// Returns the emitted length. `stk` is a caller-owned ≥ 96-byte scratch.
fn emit_page(pool: Region, nodes: Region, s: Region, dst: Region, stk: Region, count: Int) -> Int {
  let mut at: Int = 0;
  let mut sp: Int = 0;
  let mut k: Int = 0;
  while<8> k < count {
    let par = nw(nodes, k, 3);
    // close until the stack top is this node's parent
    while<12> sp > 0 && sget(stk, (sp - 1) * 8) != par {
      let top = sget(stk, (sp - 1) * 8);
      let na = emit_close(pool, nodes, dst, at, top);
      at with mut na;
      sp with mut sp - 1;
    }
    let na2 = emit_node(pool, nodes, s, dst, at, k);
    at with mut na2;
    // stage this index at the stack top; only elements COMMIT it (sp + 1) —
    // a non-element's staged word is harmlessly over-written next round.
    let kind = nw(nodes, k, 0);
    sset(stk, sp * 8, k);
    let push: Int = match kind == 0 { true -> 1  false -> 0 };
    sp with mut sp + push;
    k with mut k + 1;
  }
  while<12> sp > 0 {
    let top = sget(stk, (sp - 1) * 8);
    let na3 = emit_close(pool, nodes, dst, at, top);
    at with mut na3;
    sp with mut sp - 1;
  }
  at
}

// The Inc handler's patch RESPONSE: the Table-P patch set for write-set
// {count} — nodes 2 and 4 — serialized as consecutive fragments (the
// hx-swap-oob multi-fragment shape, plan_ui_reactivity §5a). Returns length.
fn emit_fragment(nodes: Region, s: Region, dst: Region) -> Int {
  let a = emit_binding(dst, 0, 2, sget(s, nw(nodes, 2, 6)));
  emit_binding(dst, a, 4, sget(s, nw(nodes, 4, 6)))
}

// ── the reactive tail (the reactive_dirty law, minimum slice) ─────────────
//
// State region: @0 count · @16 slot(count binding) · @24 slot(doubled
// binding). One handler: Inc — write-set {count}; generated tail recomputes
// doubled and over-writes both dependent slots.
fn on_inc(s: Region) -> Int {
  let c = sget(s, 0) + 1;
  sset(s, 0, c);
  sset(s, 16, c);
  sset(s, 24, c * 2);
  0
}

// ── the byte-for-byte assert (the html_parse inline-compare idiom) ────────

// Do `expect`'s bytes sit at `[at, at + str_len(expect))` of `dst`? A bare
// `String` slot is `String<64>`, so a > 64-byte expectation is asserted in
// ≤ 64-byte pieces at their offsets (the caller also pins the TOTAL length,
// so piecewise coverage is exact).
fn region_eq_at(dst: Region, at: Int, expect: String) -> Int {
  let el = Bytes::str_len(expect);
  let er = Bytes::of_str(expect);
  let mut bi: Int = 0;
  let mut bok: Int = 1;
  while<64> bi < el && bok == 1 {
    let pb = byte_at(dst, at + bi);
    let qb = byte_at(er, bi);
    let be: Int = match pb == qb { true -> 1  false -> 0 };
    bok with mut be;
    bi with mut bi + 1;
  }
  bok
}

fn main() -> Int {
  // The pool + the Counter node table (the plan_ui_html §4 worked example).
  let pool_src: String = "divcounterbutton x 2 = ";
  let pool = Alloc::os_acquire(64::usize);
  let plen = Bytes::str_len(pool_src);
  Bytes::copy(Bytes::of_str(pool_src), pool, 0, plen);

  let nodes = Alloc::os_acquire(512::usize);
  let neg1 = 0 - 1;
  put_node(nodes, 0, 0, 0, 3, neg1, 3, 7, 0);    // <div class="counter">
  put_node(nodes, 1, 0, 10, 6, 0, 0, 0, 0);      // <button>
  put_node(nodes, 2, 2, 0, 0, 1, 0, 0, 16);      // {count}   → slot @16
  put_node(nodes, 3, 1, 16, 7, 1, 0, 0, 0);      // " x 2 = "
  put_node(nodes, 4, 2, 0, 0, 1, 0, 0, 24);      // {doubled} → slot @24

  // The reactive burst: three Incs fill the bound-value slots (count=3,
  // doubled=6) — the reactive_dirty law, already gated there.
  let s = Alloc::os_acquire(64::usize);
  on_inc(s);
  on_inc(s);
  on_inc(s);

  // Emit the PAGE and assert it byte-for-byte: total length 103, checked in
  // two ≤ 64-byte pieces at their exact offsets (62 + 41 = 103, the whole
  // emission covered).
  let dst = Alloc::os_acquire(1024::usize);
  let stk = Alloc::os_acquire(96::usize);
  let plen2 = emit_page(pool, nodes, s, dst, stk, 5);
  let page_a: String = "<div class=\"counter\"><button><span id=\"ck-0-2\">3</span> x 2 = ";
  let page_b: String = "<span id=\"ck-0-4\">6</span></button></div>";
  let len_ok: Int = match plen2 == 103 { true -> 1  false -> 0 };
  let a_ok = region_eq_at(dst, 0, page_a);
  let b_ok = region_eq_at(dst, 62, page_b);
  let ok1: Int = match ((len_ok == 1) && (a_ok == 1)) && (b_ok == 1) { true -> 1  false -> 0 };

  // Emit the Inc PATCH FRAGMENT response and assert it byte-for-byte.
  let fdst = Alloc::os_acquire(256::usize);
  let flen = emit_fragment(nodes, s, fdst);
  let expect_frag: String = "<span id=\"ck-0-2\">3</span><span id=\"ck-0-4\">6</span>";
  let flen_ok: Int = match flen == 52 { true -> 1  false -> 0 };
  let f_ok = region_eq_at(fdst, 0, expect_frag);
  let ok2: Int = match (flen_ok == 1) && (f_ok == 1) { true -> 1  false -> 0 };

  match ok1 == 0 {
    true  -> 10
    false -> match ok2 == 0 { true -> 11  false -> 42 }
  }
}
