// Http — impl: HTTP/1.1 as PURE CkLang over the floor's byte load. Public
// surface + prose in Http.ckh. Every line here is CkLang over the registered
// floor ISA (`Floor::load/store::<u8>` + `Floor::address_at`) driven by `while<N>`
// bounded loops and register-law `let mut` cursors, plus `Bytes::copy`/`of_str`/
// `str_len` for serialization. NO production Rust, NO new intrinsic, NO floor
// change. Canonical law: plan_http.md.
//
// ABI SHAPE (debt #50). Every argument and return crosses as ≤ 2 words: a span
// is a `Region` (the 2-word `(offset, size)` pair), offsets/lengths are one-word
// `Int`s. The multi-field parses WRITE their (offset, len) pairs into a
// caller-owned `out` `Region` (two `Int` words each) rather than returning a wide
// record — the `RouteParser::match_route` captures-table idiom.
//
// NO DIV/MOD (debt #51). The `Content-Length` value is digit-accumulated
// (`acc = (acc * 10) + (b - 48)`), never `/` or `%`. Response bodies are FIXED
// byte strings (verify-don't-render), so no digit rendering (division) is ever
// needed on the serialize path.
//
// DENSE-BODY DISCIPLINE (debt #55). No call passes TWO `Region` arguments from
// inside a register-dense body: the byte scans read ONE region via `byte_at`; the
// case-fold compare reads the header region and the name region through SEPARATE
// one-region `byte_at` loads (never a two-region call); `Bytes::copy` (a
// two-region call) is reached only from the LIGHT `put_span` body. Same-precedence
// operator chains are parenthesised left-associatively (E0146), and every
// computed `usize` offset is bound to an `Int` `let` before coercion (debt #56).
//
// BOUNDS (bounded-everything — plan_http.md §0). Byte scans `while<4096>` (max
// line length), the header walk `while<256>` (max headers), the name compare
// `while<64>`, the value parse `while<20>`, the space skip `while<8>`.

mod Http

// One byte of `r` at byte offset `i` (a genuine `I8` load through the `::<u8>`
// width). The offset coerces Int -> usize by the same-width identity.
fn byte_at(r: Region, i: Int) -> u8 = Floor::load::<u8>(Floor::address_at(r, i::usize))

// ASCII case-fold one byte to lower case: an upper-case `A..Z` (65..90) maps by
// `+ 32`, every other byte is unchanged. Pure arithmetic, no table.
fn fold(b: u8) -> u8 {
  let x = b::Int;
  let lo = match x >= 65 && x <= 90 {
    true  -> x + 32
    false -> x
  };
  lo::u8
}

// Scan `r` forward from `start` and return the index of the first byte equal to
// `stop`, or `len` if none is found before the end. The `&&` short-circuits, so
// `byte_at` is read ONLY while `i < len` — never past the fence.
fn scan_to(r: Region, start: Int, len: Int, stop: u8) -> Int {
  let mut i: Int = start;
  while<4096> i < len && byte_at(r, i) != stop {
    mut i with i + 1;
  }
  i
}

// Is there a CR-LF (`\r\n` = 13,10) at index `i` (both bytes read within the
// caller's fence)? 1 = yes, 0 = no.
fn is_crlf(r: Region, i: Int) -> Int {
  match byte_at(r, i) == 13::u8 {
    true  -> match byte_at(r, i + 1) == 10::u8 { true -> 1  false -> 0 }
    false -> 0
  }
}

// Is there a blank-line terminator (`\r\n\r\n` = 13,10,13,10) at index `i`?
fn is_blank(r: Region, i: Int) -> Int {
  let a = byte_at(r, i);
  let b = byte_at(r, i + 1);
  let c = byte_at(r, i + 2);
  let d = byte_at(r, i + 3);
  match a == 13::u8 {
    true  -> match b == 10::u8 {
      true  -> match c == 13::u8 {
        true  -> match d == 10::u8 { true -> 1  false -> 0 }
        false -> 0
      }
      false -> 0
    }
    false -> 0
  }
}

// Index of the next CR-LF pair at or after `start`, or `len` if none. The fence
// `i + 1 < len` guarantees both bytes of a candidate pair are in range.
fn find_crlf(r: Region, start: Int, len: Int) -> Int {
  let mut i: Int = start;
  while<4096> i + 1 < len && is_crlf(r, i) == 0 {
    mut i with i + 1;
  }
  match i + 1 < len {
    true  -> i
    false -> len
  }
}

// Index just PAST the blank-line header terminator (`\r\n\r\n`) at or after
// `start`, or `-1` if absent. The fence `i + 3 < len` keeps all four bytes in
// range; a hit returns `i + 4` — where the body begins.
fn find_blank(r: Region, start: Int, len: Int) -> Int {
  let mut i: Int = start;
  while<4096> i + 3 < len && is_blank(r, i) == 0 {
    mut i with i + 1;
  }
  match i + 3 < len {
    true  -> i + 4
    false -> 0 - 1
  }
}

// Parse a request line (`METHOD SP path SP version CRLF`) from offset 0 of `r`,
// writing method@[0,8], path@[16,24], version@[32,40] as (offset, len) `Int`
// pairs into `out`. Only one-region calls inside (scan_to over `r`, stores over
// `out`) — no two-region call. Returns 1 iff both SPs precede `len`.
fn parse_request_line(r: Region, len: Int, out: Region) -> Int {
  let me = scan_to(r, 0, len, 32::u8);        // method end (first space)
  let ps = me + 1;                            // path start
  let pe = scan_to(r, ps, len, 32::u8);       // path end (second space)
  let vs = pe + 1;                            // version start
  let ve = scan_to(r, vs, len, 13::u8);       // version end (CR)
  let pl = pe - ps;
  let vl = ve - vs;
  Floor::store::<Int>(Floor::address_at(out, 0::usize),  0);
  Floor::store::<Int>(Floor::address_at(out, 8::usize),  me);
  Floor::store::<Int>(Floor::address_at(out, 16::usize), ps);
  Floor::store::<Int>(Floor::address_at(out, 24::usize), pl);
  Floor::store::<Int>(Floor::address_at(out, 32::usize), vs);
  Floor::store::<Int>(Floor::address_at(out, 40::usize), vl);
  match me < len {
    true  -> match pe < len { true -> 1  false -> 0 }
    false -> 0
  }
}

// Parse a status line (`version SP status SP reason CRLF`) from offset 0 of `r`,
// writing version@[0,8], status@[16,24], reason@[32,40] into `out`. The status
// span is the 3-digit code. Returns 1 iff both SPs precede `len`.
fn parse_status_line(r: Region, len: Int, out: Region) -> Int {
  let ve = scan_to(r, 0, len, 32::u8);        // version end (first space)
  let ss = ve + 1;                            // status start
  let se = scan_to(r, ss, len, 32::u8);       // status end (second space)
  let rs = se + 1;                            // reason start
  let re = scan_to(r, rs, len, 13::u8);       // reason end (CR)
  let sl = se - ss;
  let rl = re - rs;
  Floor::store::<Int>(Floor::address_at(out, 0::usize),  0);
  Floor::store::<Int>(Floor::address_at(out, 8::usize),  ve);
  Floor::store::<Int>(Floor::address_at(out, 16::usize), ss);
  Floor::store::<Int>(Floor::address_at(out, 24::usize), sl);
  Floor::store::<Int>(Floor::address_at(out, 32::usize), rs);
  Floor::store::<Int>(Floor::address_at(out, 40::usize), rl);
  match ve < len {
    true  -> match se < len { true -> 1  false -> 0 }
    false -> 0
  }
}

// Does the header at `pos` begin with the `nlen`-byte name in `name`, compared
// case-insensitively? The header byte is folded; `name` is already lower case.
// `r` and `name` are read through SEPARATE one-region `byte_at` loads — NO
// two-region call (debt #55). 1 = match, 0 = differ.
fn name_matches(r: Region, pos: Int, name: Region, nlen: Int) -> Int {
  let mut i: Int = 0;
  let mut ok: Int = 1;
  while<64> i < nlen && ok == 1 {
    let hb = fold(byte_at(r, pos + i));
    let nb = byte_at(name, i);
    mut ok with match hb == nb { true -> 1  false -> 0 };
    mut i with i + 1;
  }
  ok
}

// Skip run of ASCII spaces (32) from `start`, fenced by `< end`; return the first
// non-space index.
fn skip_ws(r: Region, start: Int, end: Int) -> Int {
  let mut i: Int = start;
  while<8> i < end && byte_at(r, i) == 32::u8 {
    mut i with i + 1;
  }
  i
}

// Digit-accumulate the decimal bytes of `r` in `[start, end)` (debt #51: no `/`,
// no `%`). Returns `-1` on any non-digit byte.
fn parse_dec(r: Region, start: Int, end: Int) -> Int {
  let mut i: Int = start;
  let mut acc: Int = 0;
  let mut bad: Int = 0;
  while<20> i < end && bad == 0 {
    let b = byte_at(r, i);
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

// One header line `[pos, le)`: if its name folds to the `nlen`-byte lower-case
// name in `name` and the next byte is `:`, digit-accumulate its value; else `-1`.
// Isolated in its own frame (the `RouteParser::step` idiom) so the dense
// match/scan logic lowers cleanly.
fn cl_line(r: Region, pos: Int, le: Int, name: Region, nlen: Int) -> Int {
  let named = name_matches(r, pos, name, nlen);
  let ce = pos + nlen;                        // the byte after the name (`:`?)
  let colon = match named == 1 {
    true  -> match byte_at(r, ce) == 58::u8 { true -> 1  false -> 0 }
    false -> 0
  };
  match colon == 1 {
    true  -> {
      let after = ce + 1;
      let vs = skip_ws(r, after, le);
      parse_dec(r, vs, le)
    }
    false -> 0 - 1
  }
}

// Scan the header lines in `[headers_start, headers_end)` for `Content-Length:`
// (case-insensitively) and return its value; `-1` if absent. The `content-length`
// name is materialised ONCE from a lower-case literal (`Bytes::of_str`) and read
// through one-region loads. The line walk is LIGHT (one `cl_line` call + a cursor
// advance); the dense per-line work lives in `cl_line`'s own frame (debt #55).
fn content_length(r: Region, headers_start: Int, headers_end: Int) -> Int {
  let nm: String = "content-length";
  let name = Bytes::of_str(nm);
  let nlen = Bytes::str_len(nm);
  let mut pos: Int = headers_start;
  let mut val: Int = 0 - 1;
  while<256> pos < headers_end && val < 0 {
    let le  = find_crlf(r, pos, headers_end);
    let got = cl_line(r, pos, le, name, nlen);
    mut val with got;
    mut pos with le + 2;
  }
  val
}

// Append `len` bytes of `src` into `dst` at cursor `at` (over `Bytes::copy` — the
// single two-region call, in this LIGHT body only) and return `at + len`.
fn put_span(dst: Region, at: Int, src: Region, len: Int) -> Int {
  Bytes::copy(src, dst, at, len);
  at + len
}

// Append the `String` literal `s`'s bytes into `dst` at `at` and return the
// advanced cursor. Framing bytes ride in the literal as `\r\n` escapes.
fn put_str(dst: Region, at: Int, s: String) -> Int {
  let n = Bytes::str_len(s);
  put_span(dst, at, Bytes::of_str(s), n)
}

// Append one CR-LF (bytes 13,10) into `dst` at `at`; return `at + 2`.
fn put_crlf(dst: Region, at: Int) -> Int {
  Floor::store::<u8>(Floor::address_at(dst, at::usize), 13::u8);
  let a1 = at + 1;
  Floor::store::<u8>(Floor::address_at(dst, a1::usize), 10::u8);
  at + 2
}
