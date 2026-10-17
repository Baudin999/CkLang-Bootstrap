// RouteParser — impl: the span-based route matcher, pure CkLang over the
// floor's byte load (`Floor::load::<u8>` + `Floor::address_at`) driven by
// `while<N>` bounded loops and register-law `let mut` cursors. Public surface +
// the "typed structure, single-pass span walk" prose in RouteParser.ckh. Every
// line here is CkLang over the registered floor ISA; NO production Rust, NO new
// intrinsic, NO floor change. Canonical law: plan_route_parsing.md.
//
// THE ONE WALK. `match_route` walks the pattern and the path in LOCKSTEP, one
// `/`-segment at a time, over a single pass. The core grammar is
// prefix-deterministic — at each segment the pattern says literal-or-capture —
// so there is no regex engine, no backtracking, no copy: every intermediate is
// a byte offset into a caller-owned `Region`. A literal segment byte-compares; a
// `{...}` capture writes the path segment's span (offset, len) into the caller's
// `captures` table and skips the pattern to the matching `}`.
//
// ABI SHAPE (debt #50 — the floor the compiler has today). Every argument and
// return crosses a fn boundary as ≤ 2 words: a `Region` is exactly the 2-word
// `(offset, size)` pair (the largest value that crosses reliably), lengths and
// cursors are one-word `Int`s. A span is therefore a `Region` (2 words); there
// is NO wider record crossing a boundary. `pattern_pos` / `path_pos` are the
// content bases the caller carves from the pattern/path `String`s via the live
// `Bytes::of_str` / `Bytes::str_len` selectors (the condemned selector tier —
// legal today, migrates mechanically at the slice-8 `Ty::String` collapse).
//
// NO DIV/MOD (debt #51). `%` / `/` do not lower on the primitive path, so the
// typed-`Int` conversion is a pure digit-accumulate: `acc = acc*10 + (b - 48)`,
// no division anywhere. Captures are addressed by `cc * 16` (multiply only).
//
// BOUNDS (bounded-everything prices the walk — plan_route_parsing.md §3). The
// segment walk is `while<64>` (max 64 segments), the byte scans and the byte
// compare `while<4096>` (max 4096-byte path/pattern), the int parse `while<20>`
// (a 64-bit value is at most 19 decimal digits). Overrunning a declared bound
// RAISES `IterationBound::Exceeded` (MA1.2), it never spins.

mod RouteParser

// One byte of a region at byte offset `i` (a genuine `I8` load through the
// `::<u8>` width). The offset coerces Int -> usize by the same-width identity
// (turbofish_two_surface).
fn byte_at(r: Region, i: Int) -> u8 = Floor::load::<u8>(Floor::address_at(r, i::usize))

// Is the pattern byte at `i` an opening brace `{` (ASCII 123) — the marker that
// opens a `{name}` / `{name: Type}` capture.
fn is_open_brace(r: Region, i: Int) -> Bool = byte_at(r, i) == 123::u8

// Scan `r` forward from `start` and return the index of the first byte equal to
// `stop`, or `len` if none is found before the end. The `&&` short-circuits, so
// `byte_at` is read ONLY while `i < len` — the walk never loads past the fence.
// Used for the segment scan (`stop` = `/` = 47) and the capture-close scan
// (`stop` = `}` = 125).
fn scan_to(r: Region, len: Int, start: Int, stop: u8) -> Int {
  let mut i: Int = start;
  while<4096> i < len && byte_at(r, i) != stop {
    mut i with i + 1;
  }
  i
}

// Parse the decimal digits of `span_pos`'s first `len` bytes into an `Int`
// (the i64 alias). Digit-accumulate ONLY — `acc = (acc * 10) + (b - 48)`, no
// `/`, no `%` (debt #51). Returns `-1` (`0 - 1`, no negative literal needed) on
// a non-digit byte. The `String`-typed placeholder in v1 is the raw span
// (identity); `Int` is this helper — the CALLER picks which, driven by the
// declared placeholder type; the matcher itself never interprets the type name.
fn parse_int(span_pos: Region, len: Int) -> Int {
  let mut i: Int = 0;
  let mut acc: Int = 0;
  let mut bad: Int = 0;
  while<20> i < len && bad == 0 {
    let b = byte_at(span_pos, i);
    let d = b::Int - 48;
    let nbad = match d >= 0 && d <= 9 {
      true  -> { mut acc with (acc * 10) + d; 0 }
      false -> 1
    };
    mut bad with nbad;
    mut i with i + 1;
  }
  match bad == 0 {
    true  -> acc
    false -> 0 - 1
  }
}

// One segment step — the per-segment body, isolated in its OWN frame so the
// dense scan / capture / byte-compare logic lowers cleanly (plan_route_parsing.md
// §7 records the two-region-call limit that forced the inline compare below).
// Reads the four cursors + the two lengths from the scratch frame `w` and writes
// the next cursors back; `captures` receives any capture span.
//
// Frame layout (all `Int`, 8 bytes each): `pi`@0, `qi`@8, `cc`@16, `st`@24
// (0 running / 1 matched / 2 mismatched), `pattern_len`@32, `path_len`@40.
fn step(pattern_pos: Region, path_pos: Region, captures: Region, w: Region) -> Unit {
  let pi = Floor::load::<Int>(Floor::address_at(w, 0::usize));
  let qi = Floor::load::<Int>(Floor::address_at(w, 8::usize));
  let cc = Floor::load::<Int>(Floor::address_at(w, 16::usize));
  let pattern_len = Floor::load::<Int>(Floor::address_at(w, 32::usize));
  let path_len    = Floor::load::<Int>(Floor::address_at(w, 40::usize));
  // End flags; `inSeg` means both cursors are mid-path.
  let atP: Int = match pi >= pattern_len { true -> 1  false -> 0 };
  let atQ: Int = match qi >= path_len    { true -> 1  false -> 0 };
  let inSeg: Int = match atP == 0 {
    true  -> match atQ == 0 { true -> 1  false -> 0 }
    false -> 0
  };
  // Segment starts (past the shared `/`) and ends. `scan_to` is fenced by
  // `< len`, so an ended cursor's out-of-range start returns at once, no load.
  let ps = pi + 1;
  let qs = qi + 1;
  let qe  = scan_to(path_pos,    path_len,    qs, 47::u8);
  let peC = scan_to(pattern_pos, pattern_len, ps, 125::u8);
  let peL = scan_to(pattern_pos, pattern_len, ps, 47::u8);
  let pnL = peL - ps;
  // `cap` = the pattern segment opens with `{` (byte at `ps` read ONLY when
  // in-segment). `litOk` = an in-segment literal of equal length whose bytes
  // match (the inline compare below early-exits on the first difference).
  let cap: Int = match inSeg == 1 {
    true  -> match is_open_brace(pattern_pos, ps) { true -> 1  false -> 0 }
    false -> 0
  };
  // Inline byte compare of the pattern vs path segment (pnL bytes) — one-region
  // `byte_at` loads only, NO two-region call (a two-region call inside this dense
  // body overruns the backend; plan_route_parsing.md §7). Early-exit on the first
  // difference. `bok` is meaningful only on the literal-equal-length path; it is
  // computed unconditionally and ignored elsewhere.
  let mut bi: Int = 0;
  let mut bok: Int = 1;
  while<4096> bi < pnL && bok == 1 {
    let pb = byte_at(pattern_pos, ps + bi);
    let qb = byte_at(path_pos, qs + bi);
    let be: Int = match pb == qb { true -> 1  false -> 0 };
    mut bok with be;
    mut bi with bi + 1;
  }
  let litOk: Int = match inSeg == 1 {
    true  -> match cap == 0 {
      true  -> match pnL == qe - qs {
        true  -> bok
        false -> 0
      }
      false -> 0
    }
    false -> 0
  };
  let nst: Int = match atP == 1 {
    true  -> match atQ == 1 { true -> 1  false -> 2 }
    false -> match atQ == 1 {
      true  -> 2
      false -> match cap == 1 {
        true  -> 0
        false -> match litOk == 1 { true -> 0  false -> 2 }
      }
    }
  };
  let npi: Int = match cap == 1 {
    true  -> peC + 1
    false -> match litOk == 1 { true -> peL  false -> pi }
  };
  let nqi: Int = match cap == 1 {
    true  -> qe
    false -> match litOk == 1 { true -> qe  false -> qi }
  };
  let ncc: Int = match cap == 1 {
    true  -> {
      let o0: Int = cc * 16;
      let o1: Int = cc * 16 + 8;
      Floor::store::<Int>(Floor::address_at(captures, o0::usize), qs);
      Floor::store::<Int>(Floor::address_at(captures, o1::usize), qe - qs);
      cc + 1
    }
    false -> cc
  };
  Floor::store::<Int>(Floor::address_at(w, 0::usize),  npi);
  Floor::store::<Int>(Floor::address_at(w, 8::usize),  nqi);
  Floor::store::<Int>(Floor::address_at(w, 16::usize), ncc);
  Floor::store::<Int>(Floor::address_at(w, 24::usize), nst);
}

// Match `path_pos` (length `path_len`) against the route pattern `pattern_pos`
// (length `pattern_len`), writing each capture's span (offset then len, two
// `Int` words = 16 bytes) into the caller-owned `captures` table. Returns the
// capture COUNT on a full match, or `-1` on any mismatch. Single pass, span
// based: the four cursors + the two lengths live in ONE fixed 64-byte scratch
// frame acquired per call and released on return (the `Bytes::copy`
// per-call-scratch idiom; a bounded frame, never per-segment allocation, never
// heap growth). The loop drives one `step` per segment (the io_tcp
// `stream`/`accumulate` shape), each in its own frame; `mmap` zero-fills the
// cursors, so only the two lengths are seeded.
fn match_route(pattern_pos: Region, pattern_len: Int, path_pos: Region, path_len: Int, captures: Region) -> Int {
  let w = Alloc::os_acquire(64::usize);
  Floor::store::<Int>(Floor::address_at(w, 32::usize), pattern_len);
  Floor::store::<Int>(Floor::address_at(w, 40::usize), path_len);
  while<64> Floor::load::<Int>(Floor::address_at(w, 24::usize)) == 0 {
    step(pattern_pos, path_pos, captures, w);
  }
  let fst = Floor::load::<Int>(Floor::address_at(w, 24::usize));
  let fcc = Floor::load::<Int>(Floor::address_at(w, 16::usize));
  Alloc::os_release(w);
  match fst == 1 { true -> fcc  false -> 0 - 1 }
}
