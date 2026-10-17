// html_parse — the UI exploration stone: the closed HTML v0 subset
// (plan_ui_html.md §1) parsed to a FLAT, BOUNDED node table in PURE CkLang
// over the registered floor ISA — the RouteParser discipline verbatim (span
// based, single pass, `while<N>` ceilings, `let mut` cursors, no `/`/`%`,
// zero allocation beyond caller-owned regions, NO production Rust, NO new
// intrinsic, NO floor change). It proves plan_ui_html.md §0 on today's
// compiler: a component's markup parses ONCE into a table of bounded records
// — there is no DOM, no tree objects, no pointers, only indices and spans.
//
// THE GRAMMAR SLICE PROVEN HERE: elements from the closed roster shape
// (`<tag …>` / `</tag>`), nesting to the D=12 stack bound, ONE quoted
// attribute (`class="…"`), and text runs. Bindings/events are span
// classifications over the same walk and land with the Css.ck step
// (plan_ui_native.md §9·3); nothing here precludes them.
//
// THE NODE TABLE (the plan_ui_html.md §3 model, bootstrap flat-region
// spelling — one word per field, the RouteParser-captures idiom; the packed
// `record Node` migrates mechanically at the values slice). Six words = 48
// bytes per node, indexed `idx * 48`:
//   w0 kind    — 0 element, 1 text
//   w1 off     — span offset into the doc region (tag name / text run)
//   w2 len     — span length
//   w3 parent  — parent node index, -1 for the root
//   w4 coff    — class-value span offset (0 = none)
//   w5 clen    — class-value span length (0 = none)
//
// BOUNDS (plan_ui_html.md §1d, stone-sized): nodes ≤ 32, depth ≤ 12, tag
// name ≤ 32-byte scan, doc ≤ 4096, parse loop `while<512>`. Malformed
// SOURCE is an error VALUE (a negative code from `parse` — the
// plan_actor_networking §3a split: input errors are data, ceiling overruns
// raise), proven by the unclosed-element case below.
//
// THE PROOF: parse
//   <div class="tree"><span>a.ck</span><span>b.ck</span><p>ok</p></div>
// and assert the table SHAPE — seven nodes, kinds, parent links — and the
// spans BYTE-FOR-BYTE ("div", "tree", "a.ck", "b.ck", "ok"); then parse the
// unclosed `<div><span></span>` and assert the negative code. Distinct exit
// codes name the failing check (10..17); exit 42 iff every check holds.
// Gated by `ck_driver/tests/html_parse_run.rs` (exit 42, freestanding —
// empty NEEDED, no libc/`ck_rt` symbols).

mod Main

// One byte of a region at byte offset `i` (the RouteParser idiom).
fn byte_at(r: Region, i: Int) -> u8 = Floor::load::<u8>(Floor::address_at(r, i::usize))

// Scan `r` forward from `start` to the first byte equal to `stop`, fenced by
// `len` (short-circuit `&&`: no load at or past the fence). Returns `len` if
// absent — the RouteParser `scan_to`, re-spelled here so the stone is
// self-contained (Html.ck, its stdlib home, extracts it — plan_ui_html §7).
fn scan_to(r: Region, len: Int, start: Int, stop: u8) -> Int {
  let mut i: Int = start;
  while<4096> i < len && byte_at(r, i) != stop {
    mut i with i + 1;
  }
  i
}

// Is `b` a tag-name byte (a-z A-Z 0-9)? Compared through `::Int` (the
// Types.ck `dir::Int == 83` idiom) so only int ordering is needed.
fn is_name(b: u8) -> Int {
  let v = b::Int;
  match ((v >= 97) && (v <= 122)) || (((v >= 65) && (v <= 90)) || ((v >= 48) && (v <= 57))) {
    true  -> 1
    false -> 0
  }
}

// Scan past a run of tag-name bytes (the tag-length bound of the grammar).
fn scan_name(r: Region, len: Int, start: Int) -> Int {
  let mut i: Int = start;
  while<32> i < len && is_name(byte_at(r, i)) == 1 {
    mut i with i + 1;
  }
  i
}

// ── the parse frame `w` (all Int words; mmap zero-fills) ──────────────────
//   @0 i (cursor)   @8 nc (node count)   @16 depth   @24 st   @32 len
//   @40 + k*8: the open-element stack, k < 12
// st: 0 running · 1 done-ok · 2 EOF with unclosed elements · 3 close without
// open · 4 depth overflow · 5 text outside the root · 6 node overflow ·
// 9 empty document.

fn wget(w: Region, o: Int) -> Int = Floor::load::<Int>(Floor::address_at(w, o::usize))

// Every mutating helper below returns a DUMMY Int (discarded at the call
// site) — the Ring.ck guard convention: a `match` whose arms are calls
// lowers on the bootstrap floor only in Int-valued form (a Unit-armed match
// of calls is an "unsupported Floor IR form" today); the dummy word keeps
// every arm Int-typed. The RouteParser §7 split-the-dense-body discipline,
// applied to match arms.
fn wset(w: Region, o: Int, v: Int) -> Int {
  Floor::store::<Int>(Floor::address_at(w, o::usize), v);
  0
}

// Write node `idx`'s six words (the flat table spelling above).
fn put_node(nodes: Region, idx: Int, kind: Int, off: Int, len: Int, parent: Int, coff: Int, clen: Int) -> Int {
  let b = idx * 48;
  let o1 = b + 8;
  let o2 = b + 16;
  let o3 = b + 24;
  let o4 = b + 32;
  let o5 = b + 40;
  Floor::store::<Int>(Floor::address_at(nodes, b::usize), kind);
  Floor::store::<Int>(Floor::address_at(nodes, o1::usize), off);
  Floor::store::<Int>(Floor::address_at(nodes, o2::usize), len);
  Floor::store::<Int>(Floor::address_at(nodes, o3::usize), parent);
  Floor::store::<Int>(Floor::address_at(nodes, o4::usize), coff);
  Floor::store::<Int>(Floor::address_at(nodes, o5::usize), clen);
  0
}

// Read word `f` of node `idx` back out of the table.
fn nw(nodes: Region, idx: Int, f: Int) -> Int {
  let o = idx * 48 + f * 8;
  Floor::load::<Int>(Floor::address_at(nodes, o::usize))
}

// The current parent index: the stack top, or -1 at the root. The stack slot
// for depth d-1 sits at 40 + (d-1)*8 = 32 + d*8; the arm only evaluates when
// depth > 0 (match arms are branches), so the offset is never negative.
fn parent_of(w: Region, depth: Int) -> Int {
  match depth == 0 {
    true  -> 0 - 1
    false -> {
      let so = 32 + depth * 8;
      Floor::load::<Int>(Floor::address_at(w, so::usize))
    }
  }
}

// Push an opened element (node index `nc`) on the stack, or set the
// depth-overflow error (4).
fn push_open(w: Region, nc: Int) -> Int {
  let depth = wget(w, 16);
  match depth >= 12 {
    true  -> wset(w, 24, 4)
    false -> {
      let so = 40 + depth * 8;
      Floor::store::<Int>(Floor::address_at(w, so::usize), nc);
      wset(w, 16, depth + 1)
    }
  }
}

// One OPEN-tag step: `<tag ...>` / `<tag .../>` at the cursor. Emits an
// element node (tag span; class span when a quoted attribute value is
// present inside the tag), pushes non-self-closing elements on the stack,
// and advances past the `>`. All scans are fenced; the class value is the
// FIRST quoted span inside the tag (one attribute per element — the §1c v0
// bound). Node overflow is the error value 6.
fn open_step(doc: Region, nodes: Region, w: Region) -> Int {
  let i = wget(w, 0);
  let nc = wget(w, 8);
  let depth = wget(w, 16);
  let len = wget(w, 32);
  let ns = i + 1;
  let ne = scan_name(doc, len, ns);
  let gt = scan_to(doc, len, ne, 62::u8);
  let before = gt - 1;
  let selfc: Int = match byte_at(doc, before) == 47::u8 { true -> 1  false -> 0 };
  let cq1 = scan_to(doc, gt, ne, 34::u8);
  let has_attr: Int = match cq1 < gt { true -> 1  false -> 0 };
  let vstart = cq1 + 1;
  let cq2 = scan_to(doc, gt, vstart, 34::u8);
  let coff: Int = match has_attr == 1 { true -> vstart  false -> 0 };
  let clen: Int = match has_attr == 1 { true -> cq2 - vstart  false -> 0 };
  let par = parent_of(w, depth);
  match nc >= 32 {
    true  -> wset(w, 24, 6)
    false -> {
      put_node(nodes, nc, 0, ns, ne - ns, par, coff, clen);
      wset(w, 8, nc + 1);
      wset(w, 0, gt + 1);
      match selfc == 1 {
        true  -> 0
        false -> push_open(w, nc)
      }
    }
  }
}

// One CLOSE-tag step: `</tag>` at the cursor — pop the stack, advance past
// the `>`. A close with nothing open is the error value 3.
fn close_step(doc: Region, w: Region) -> Int {
  let i = wget(w, 0);
  let depth = wget(w, 16);
  let len = wget(w, 32);
  let j = scan_to(doc, len, i, 62::u8);
  match depth == 0 {
    true  -> wset(w, 24, 3)
    false -> {
      wset(w, 16, depth - 1);
      wset(w, 0, j + 1)
    }
  }
}

// Emit a text node (the depth > 0 case; node overflow is the error 6).
fn text_emit(doc: Region, nodes: Region, w: Region) -> Int {
  let i = wget(w, 0);
  let nc = wget(w, 8);
  let depth = wget(w, 16);
  let len = wget(w, 32);
  let j = scan_to(doc, len, i, 60::u8);
  match nc >= 32 {
    true  -> wset(w, 24, 6)
    false -> {
      let par = parent_of(w, depth);
      put_node(nodes, nc, 1, i, j - i, par, 0, 0);
      wset(w, 8, nc + 1);
      wset(w, 0, j)
    }
  }
}

// One TEXT step: a run up to the next `<`. Text belongs to the open element
// (text at the root is the error value 5 — the one-root rule of §1a).
fn text_step(doc: Region, nodes: Region, w: Region) -> Int {
  let depth = wget(w, 16);
  match depth == 0 {
    true  -> wset(w, 24, 5)
    false -> text_emit(doc, nodes, w)
  }
}

// The EOF verdict: done-ok (1) only with every element closed and at least
// one node emitted; unclosed elements are the error 2, an empty document 9.
// The status is computed as an Int-valued match (the RouteParser `nst`
// shape) and stored once.
fn eof_step(w: Region) -> Int {
  let nc = wget(w, 8);
  let depth = wget(w, 16);
  let st: Int = match depth == 0 {
    true  -> match nc == 0 { true -> 9  false -> 1 }
    false -> 2
  };
  wset(w, 24, st)
}

// Dispatch a `<...` at the cursor: close tag or open tag. The one lookahead
// (`byte_at(doc, i + 1)`) reads at most one byte past `len`, inside the
// zero-filled 4096-byte doc region — never past the region.
fn tag_step(doc: Region, nodes: Region, w: Region) -> Int {
  let i = wget(w, 0);
  match byte_at(doc, i + 1) == 47::u8 {
    true  -> close_step(doc, w)
    false -> open_step(doc, nodes, w)
  }
}

// Dispatch a non-EOF byte: a tag (`<`) or a text run.
fn body_step(doc: Region, nodes: Region, w: Region) -> Int {
  let i = wget(w, 0);
  match byte_at(doc, i) == 60::u8 {
    true  -> tag_step(doc, nodes, w)
    false -> text_step(doc, nodes, w)
  }
}

// One parse step: EOF check, then dispatch.
fn step(doc: Region, nodes: Region, w: Region) -> Int {
  let i = wget(w, 0);
  let len = wget(w, 32);
  match i >= len {
    true  -> eof_step(w)
    false -> body_step(doc, nodes, w)
  }
}

// Parse `[0, len)` of `doc` into the caller-owned `nodes` table. Returns the
// node COUNT on success, or the NEGATIVE error code (the §3a error-as-data
// split; the `match_route` shape). The scratch frame is one 136-byte region
// acquired per call and released on return.
fn parse(doc: Region, len: Int, nodes: Region) -> Int {
  let w = Alloc::os_acquire(136::usize);
  Floor::store::<Int>(Floor::address_at(w, 32::usize), len);
  while<512> Floor::load::<Int>(Floor::address_at(w, 24::usize)) == 0 {
    step(doc, nodes, w);
  }
  let st = wget(w, 24);
  let nc = wget(w, 8);
  Alloc::os_release(w);
  match st == 1 { true -> nc  false -> 0 - st }
}

// Does the table span `[off, off+len)` of `doc` hold exactly `expect`'s
// bytes? Length gate first, then an INLINE one-region-per-load byte compare
// (`Bytes::byte_eq` — a two-region call — overruns the bootstrap backend
// exactly as plan_route_parsing.md §7 records; RouteParser inlined its
// compare for the same reason).
fn span_eq(doc: Region, off: Int, len: Int, expect: String) -> Int {
  let el = Bytes::str_len(expect);
  let er = Bytes::of_str(expect);
  match len == el {
    true  -> {
      let mut bi: Int = 0;
      let mut bok: Int = 1;
      while<64> bi < len && bok == 1 {
        let pb = byte_at(doc, off + bi);
        let qb = byte_at(er, bi);
        let be: Int = match pb == qb { true -> 1  false -> 0 };
        mut bok with be;
        mut bi with bi + 1;
      }
      bok
    }
    false -> 0
  }
}

// The verdict fold: the first failing check names the exit (10..17); all
// pass -> 42 (the route_parse distinct-exit discipline).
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
  // The component source, copied into an owned zero-filled region (spans
  // stay valid, the one-byte lookahead stays fenced). The document is 67 bytes
  // — PAST what a bare `String` (which IS `String<64>`) holds — so it is
  // written as two pieces and copied back-to-back, the `browser_emit`
  // precedent. The `let` slot coercion is fit-gated on the exact measure
  // (`plan_values_02.md` §1.4): 52 and 15 bytes each coerce into a `String`
  // slot, while 67 into the same slot has no operation at all (E0715 — a
  // bounded container never drops content). Declaring `String` for a 67-byte
  // value used to pass silently, which is exactly the under-reservation this
  // gate closes.
  let src_a: String = "<div class=\"tree\"><span>a.ck</span><span>b.ck</span>";
  let src_b: String = "<p>ok</p></div>";
  let doc = Alloc::os_acquire(4096::usize);
  let len_a = Bytes::str_len(src_a);
  let len_b = Bytes::str_len(src_b);
  let slen = len_a + len_b;
  Bytes::copy(Bytes::of_str(src_a), doc, 0, len_a);
  Bytes::copy(Bytes::of_str(src_b), doc, len_a, len_b);
  let nodes = Alloc::os_acquire(2048::usize);

  // Expected table: 0 div(class=tree) · 1 span · 2 text a.ck · 3 span ·
  // 4 text b.ck · 5 p · 6 text ok — parents 0←1←2, 0←3←4, 0←5←6.
  let n = parse(doc, slen, nodes);
  let neg1 = 0 - 1;

  // Expected span texts, bound through `: String` slots — the annotated-let
  // slot coercion widens each tight literal (`String<4>`) to the unsized
  // `String` the fn parameter takes; a bare literal at a call boundary does
  // not coerce (E0702 — the route_parse precedent).
  let s_div:  String = "div";
  let s_tree: String = "tree";
  let s_span: String = "span";
  let s_ack:  String = "a.ck";
  let s_bck:  String = "b.ck";
  let s_p:    String = "p";
  let s_ok:   String = "ok";

  let ok1: Int = match n == 7 { true -> 1  false -> 0 };

  // node 0: element, root, tag "div", class "tree".
  let k0 = nw(nodes, 0, 0);
  let p0 = nw(nodes, 0, 3);
  let t0 = span_eq(doc, nw(nodes, 0, 1), nw(nodes, 0, 2), s_div);
  let ok2: Int = match ((k0 == 0) && (p0 == neg1)) && (t0 == 1) { true -> 1  false -> 0 };
  let ok3: Int = span_eq(doc, nw(nodes, 0, 4), nw(nodes, 0, 5), s_tree);

  // node 1: element span, child of 0.
  let k1 = nw(nodes, 1, 0);
  let p1 = nw(nodes, 1, 3);
  let t1 = span_eq(doc, nw(nodes, 1, 1), nw(nodes, 1, 2), s_span);
  let ok4: Int = match ((k1 == 0) && (p1 == 0)) && (t1 == 1) { true -> 1  false -> 0 };

  // node 2: text "a.ck", child of 1.
  let k2 = nw(nodes, 2, 0);
  let p2 = nw(nodes, 2, 3);
  let t2 = span_eq(doc, nw(nodes, 2, 1), nw(nodes, 2, 2), s_ack);
  let ok5: Int = match ((k2 == 1) && (p2 == 1)) && (t2 == 1) { true -> 1  false -> 0 };

  // node 4: text "b.ck", child of the SECOND span (node 3).
  let k4 = nw(nodes, 4, 0);
  let p4 = nw(nodes, 4, 3);
  let t4 = span_eq(doc, nw(nodes, 4, 1), nw(nodes, 4, 2), s_bck);
  let ok6: Int = match ((k4 == 1) && (p4 == 3)) && (t4 == 1) { true -> 1  false -> 0 };

  // node 5: element p under the root; node 6: text "ok" under it.
  let p5 = nw(nodes, 5, 3);
  let t5 = span_eq(doc, nw(nodes, 5, 1), nw(nodes, 5, 2), s_p);
  let p6 = nw(nodes, 6, 3);
  let t6 = span_eq(doc, nw(nodes, 6, 1), nw(nodes, 6, 2), s_ok);
  let ok7: Int = match ((t5 == 1) && (p5 == 0)) && ((t6 == 1) && (p6 == 5)) { true -> 1  false -> 0 };

  // Malformed: an unclosed element is an ERROR VALUE (negative), no raise.
  let bad: String = "<div><span></span>";
  let doc2 = Alloc::os_acquire(4096::usize);
  let blen = Bytes::str_len(bad);
  Bytes::copy(Bytes::of_str(bad), doc2, 0, blen);
  let m = parse(doc2, blen, nodes);
  let ok8: Int = match m < 0 { true -> 1  false -> 0 };

  verdict(ok1, ok2, ok3, ok4, ok5, ok6, ok7, ok8)
}
