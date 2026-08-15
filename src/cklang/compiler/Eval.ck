mod Eval

// The constant-expression evaluator of ckc.ck. Every number this module
// produces is a number the compiler computes from source (Law 1): there is
// no token buffer, no node arena, no symbol table in memory. The source
// region IS the symbol table — a name resolves by re-scanning the decl
// section — the call stack IS the traversal, and every intermediate lives
// in a frame the compiler placed.
//
// The grammar (ONE operator per level; a same-precedence chain does not
// parse — the walk simply stops, which is E0146's law made structural):
//
//    expr  := mul (('+' | '-') mul)?
//    mul   := atom (('*' | '/' | '%') atom)?
//    atom  := int_lit
//           | NAME                             value ref
//           | NAME '(' [expr (',' expr)*] ')'  call (fn bodies only)
//           | '(' NAME ')' '::' 'Int'          the u8-const widening
//           | '(' expr ')'
//    body  := ('let' NAME '=' expr ';')* expr
//
// ENVELOPES — each guard fires BEFORE the recursion it protects, so no
// input can reach a `rec<N>` reservation. Exhausting one is a panic-class
// defect, never an accepted outcome:
//
//    paren depth per expression   <= 8   a 9th nesting is err 8
//    const-reference chain        <= 8   a 9th link is err 6
//    call depth                   <= 8   a 9th nested call is err 10
//    lets per body                <= 4   a 5th let is err 14
//    args per call                <= 4   a 5th argument is err 1
//
// A "nesting" is a paren OR a call's argument list: the call's parentheses
// ARE parentheses, so one number bounds every descent inside one
// expression. A fn body and a const initializer each start a NEW
// expression, so each resets the paren depth to 0.
//
// The chain and call envelopes are EXACT cycle detection, not heuristics.
// Recognize refuses a program with more than 8 consts or more than 8 fns
// before any eval runs, so by pigeonhole a 9th const link must revisit a
// const (a cycle) and a 9th nested call must revisit a fn (recursion —
// `rec<N>`'s business, not this slice's).
//
// THE ERROR TABLE (EvalOut.err; 0 = ok). 2, 7, 12 and 13 are Recognize's:
//
//     1  shape refusal / unknown name      6  const cycle
//     3  u8 value outside 0..=255          8  paren depth > 8
//     4  divisor is zero                   9  duplicate name
//     5  Int overflow                     10  call chain > 8
//    11  arity mismatch                   14  lets > 4
//
// Kind codes are Lexer::kind_code's published table: 1 Ident, 2 IntLit,
// 7 Glyph, 40 '{', 41 '}', 42 '(', 43 ')', 50 '::', 51 ':', 52 ';',
// 53 ',', 57 '->', 59 '=', 98 Eof, 101 KwMod, 104 KwFn, 111 KwConst,
// 128 KwLet.

record EvalOut { err: Int, value: Int, after: Int }

// ── the declared numbers ──────────────────────────────────────────────────
// Every named number is a fn returning its literal. A module const under an
// operator in a fn body ICEs the bootstrap today; a fn is the shape that
// folds identically without touching that residue.

fn max_int() -> Int = 9223372036854775807

fn min_int() -> Int = (0 - 9223372036854775807) - 1

fn max_pd() -> Int = 8

fn max_chain() -> Int = 8

fn max_call() -> Int = 8

fn max_lets() -> Int = 4

fn max_args() -> Int = 4

// Recognize's own caps, the pigeonhole's other half — a scan examines at
// most this many decls and then stops.
fn max_decls() -> Int = 8

// ── outcomes ──────────────────────────────────────────────────────────────

fn ok_out(v: Int, after: Int) -> EvalOut = EvalOut { err: 0, value: v, after: after }

fn err_out(e: Int) -> EvalOut = EvalOut { err: e, value: 0, after: 0 }

// ── the frame: 4 params + 4 lets, fixed slots, read by an if-chain ────────
// One visibility set, no shadowing (Law 2): a binding's spelling is unique
// across the frame, the consts and the fns, so slot order IS binding order
// and the first match is the only match.

record Slots {
   n: Int,
   n0: Span, v0: Int,
   n1: Span, v1: Int,
   n2: Span, v2: Int,
   n3: Span, v3: Int,
   n4: Span, v4: Int,
   n5: Span, v5: Int,
   n6: Span, v6: Int,
   n7: Span, v7: Int,
}

fn nil_span() -> Span = Span { start: 0, end: 0 }

fn empty_frame() -> Slots =
   Slots {
      n: 0,
      n0: nil_span(), v0: 0,
      n1: nil_span(), v1: 0,
      n2: nil_span(), v2: 0,
      n3: nil_span(), v3: 0,
      n4: nil_span(), v4: 0,
      n5: nil_span(), v5: 0,
      n6: nil_span(), v6: 0,
      n7: nil_span(), v7: 0,
   }

fn pick(i: Int, w: Int, nv: Int, ov: Int) -> Int = if i == w { nv } else { ov }

fn pick_span(i: Int, w: Int, nv: Span, ov: Span) -> Span = if i == w { nv } else { ov }

// The frame with one more binding. Slot `f.n` takes it; every other slot is
// carried unchanged. Nothing allocates: the result is a value the caller's
// frame already holds room for.
fn bind(f: Slots, sp: Span, v: Int) -> Slots =
   Slots {
      n: f.n + 1,
      n0: pick_span(f.n, 0, sp, f.n0), v0: pick(f.n, 0, v, f.v0),
      n1: pick_span(f.n, 1, sp, f.n1), v1: pick(f.n, 1, v, f.v1),
      n2: pick_span(f.n, 2, sp, f.n2), v2: pick(f.n, 2, v, f.v2),
      n3: pick_span(f.n, 3, sp, f.n3), v3: pick(f.n, 3, v, f.v3),
      n4: pick_span(f.n, 4, sp, f.n4), v4: pick(f.n, 4, v, f.v4),
      n5: pick_span(f.n, 5, sp, f.n5), v5: pick(f.n, 5, v, f.v5),
      n6: pick_span(f.n, 6, sp, f.n6), v6: pick(f.n, 6, v, f.v6),
      n7: pick_span(f.n, 7, sp, f.n7), v7: pick(f.n, 7, v, f.v7),
   }

// The slot index a name spells, or -1. Params precede lets, in binding
// order.
fn frame_index(src: Region, f: Slots, sp: Span) -> Int {
   if (f.n > 0) && Token::span_eq(src, sp.start, sp.end, f.n0.start, f.n0.end) { 0 }
   else if (f.n > 1) && Token::span_eq(src, sp.start, sp.end, f.n1.start, f.n1.end) { 1 }
   else if (f.n > 2) && Token::span_eq(src, sp.start, sp.end, f.n2.start, f.n2.end) { 2 }
   else if (f.n > 3) && Token::span_eq(src, sp.start, sp.end, f.n3.start, f.n3.end) { 3 }
   else if (f.n > 4) && Token::span_eq(src, sp.start, sp.end, f.n4.start, f.n4.end) { 4 }
   else if (f.n > 5) && Token::span_eq(src, sp.start, sp.end, f.n5.start, f.n5.end) { 5 }
   else if (f.n > 6) && Token::span_eq(src, sp.start, sp.end, f.n6.start, f.n6.end) { 6 }
   else if (f.n > 7) && Token::span_eq(src, sp.start, sp.end, f.n7.start, f.n7.end) { 7 }
   else { 0 - 1 }
}

fn slot_value(f: Slots, i: Int) -> Int {
   if i == 0 { f.v0 }
   else if i == 1 { f.v1 }
   else if i == 2 { f.v2 }
   else if i == 3 { f.v3 }
   else if i == 4 { f.v4 }
   else if i == 5 { f.v5 }
   else if i == 6 { f.v6 }
   else { f.v7 }
}

// ── the evaluation context ────────────────────────────────────────────────
// `sec` is where the decl section starts (just after `mod Main`) — every
// scan begins there. `is_u8` selects the u8 value law. `in_fn` is whether a
// call is in the shape at all: a const initializer refuses one (err 1).

record Cx {
   sec: Int,
   is_u8: Bool,
   in_fn: Bool,
   chain: Int,
   call: Int,
   pd: Int,
   fr: Slots,
}

fn top_cx(sec: Int, is_u8: Bool, in_fn: Bool) -> Cx =
   Cx { sec: sec, is_u8: is_u8, in_fn: in_fn, chain: 0, call: 0, pd: 0, fr: empty_frame() }

// One nesting deeper — a paren or a call's argument list, the same number.
fn deeper(cx: Cx) -> Cx =
   Cx { sec: cx.sec, is_u8: cx.is_u8, in_fn: cx.in_fn, chain: cx.chain, call: cx.call, pd: cx.pd + 1, fr: cx.fr }

// The u8 value law, for the widening atom's operand.
fn u8_cx(cx: Cx) -> Cx =
   Cx { sec: cx.sec, is_u8: true, in_fn: cx.in_fn, chain: cx.chain, call: cx.call, pd: cx.pd, fr: cx.fr }

// A const initializer is a NEW expression: paren depth 0, no frame, no
// calls, one more link on the chain.
fn const_cx(cx: Cx) -> Cx =
   Cx { sec: cx.sec, is_u8: cx.is_u8, in_fn: false, chain: cx.chain + 1, call: cx.call, pd: 0, fr: empty_frame() }

// A callee body is a NEW expression at one more call level, with exactly
// the param bindings. The chain resets: a const chain cannot run through a
// fn, so its pigeonhole is per body.
fn callee_cx(cx: Cx, fr: Slots) -> Cx =
   Cx { sec: cx.sec, is_u8: false, in_fn: true, chain: 0, call: cx.call + 1, pd: 0, fr: fr }

fn with_bind(cx: Cx, sp: Span, v: Int) -> Cx =
   Cx { sec: cx.sec, is_u8: cx.is_u8, in_fn: cx.in_fn, chain: cx.chain, call: cx.call, pd: cx.pd, fr: bind(cx.fr, sp, v) }

// ── checked arithmetic (CERT INT32-C forms) ───────────────────────────────
// Every op is pre-checked so the machine op can never wrap or trap. The
// check itself never overflows: each division's divisor is non-zero and no
// divisor is -1 with MIN as the dividend.

// a + b leaves the word iff b > 0 and a > MAX - b, or b < 0 and a < MIN - b.
fn add_ovf(a: Int, b: Int) -> Bool {
   if b > 0 { a > max_int() - b }
   else if b < 0 { a < min_int() - b }
   else { false }
}

// a - b leaves the word iff b > 0 and a < MIN + b, or b < 0 and a > MAX + b.
fn sub_ovf(a: Int, b: Int) -> Bool {
   if b > 0 { a < min_int() + b }
   else if b < 0 { a > max_int() + b }
   else { false }
}

// a * b leaves the word, by quadrant. Division truncates toward zero, which
// is what each bound needs: the quotient is the largest cofactor that still
// fits.
fn mul_ovf(a: Int, b: Int) -> Bool {
   if a == 0 { false }
   else if b == 0 { false }
   else if a > 0 {
      if b > 0 { a > max_int() / b } else { b < min_int() / a }
   }
   else {
      if b > 0 { a < min_int() / b } else { b < max_int() / a }
   }
}

// A u8 context computes the same ops in the checked word and then demands
// the result lie in 0..=255 — every literal and every intermediate, both
// directions (Law 4).
fn u8_guard(v: Int, after: Int, is_u8: Bool) -> EvalOut {
   if is_u8 {
      if (v < 0) || (v > 255) { err_out(3) } else { ok_out(v, after) }
   }
   else { ok_out(v, after) }
}

fn apply_add(op: Int, a: Int, b: Int, after: Int, is_u8: Bool) -> EvalOut {
   if op == 43 {
      if add_ovf(a, b) { err_out(5) } else { u8_guard(a + b, after, is_u8) }
   }
   else {
      if sub_ovf(a, b) { err_out(5) } else { u8_guard(a - b, after, is_u8) }
   }
}

fn apply_mul(op: Int, a: Int, b: Int, after: Int, is_u8: Bool) -> EvalOut {
   if op == 42 {
      if mul_ovf(a, b) { err_out(5) } else { u8_guard(a * b, after, is_u8) }
   }
   else if b == 0 { err_out(4) }
   else if (a == min_int()) && (b == (0 - 1)) { err_out(5) }
   else if op == 47 { u8_guard(a / b, after, is_u8) }
   else { u8_guard(a % b, after, is_u8) }
}

// ── the operator token ────────────────────────────────────────────────────
// An operator is a Glyph token of span length 1; its one byte names it.
// A longer glyph (an operator pair) is not an operator here: the walk stops
// and the caller sees the leftover position.

fn op_char(src: Region, t: Token) -> Int {
   if Lexer::kind_code(t.kind) != 7 { 0 }
   else if (t.span.end - t.span.start) != 1 { 0 }
   else { Bytes::at(src, t.span.start)::Int }
}

fn is_add_op(op: Int) -> Bool = (op == 43) || (op == 45)

fn is_mul_op(op: Int) -> Bool = ((op == 42) || (op == 47)) || (op == 37)

// ── the integer literal ───────────────────────────────────────────────────

record Fold { err: Int, value: Int }

// Every byte of the span is a decimal digit. A non-decimal IntLit token
// (0x…-ish forms) is not this shape. The walk is a BINARY SPLIT: a span of
// the 65536-byte source envelope halves to a single byte in 16 steps, so a
// path holds 17 activations (16 halvings plus the leaf) — rec<17> reserves
// 18, one spare over the envelope's own worst case.
fn rec<17> digits_ok(src: Region, s: Int, e: Int) -> Bool {
   if s >= e { true }
   else if (e - s) == 1 {
      let b = Bytes::at(src, s);
      (b >= 48::u8) && (b <= 57::u8)
   }
   else {
      let m = s + (e - s) / 2;
      digits_ok(src, s, m) && digits_ok(src, m, e)
   }
}

// Fold at most 19 digits (the length gate ran first) with a per-step growth
// pre-check: acc*10 + d exceeds MAX exactly when acc > (MAX - d)/10, and
// that division is exact for the integer acc.
fn rec<19> fold_digits(src: Region, s: Int, e: Int, acc: Int) -> Fold {
   if s >= e { Fold { err: 0, value: acc } }
   else {
      let d = Bytes::at(src, s)::Int - 48;
      if acc > (max_int() - d) / 10 { Fold { err: 5, value: 0 } }
      else { fold_digits(src, s + 1, e, acc * 10 + d) }
   }
}

// Every 20-digit decimal exceeds the word, so the length is the first gate
// and the fold never sees a span it cannot pre-check.
fn eval_int_lit(src: Region, t: Token, is_u8: Bool) -> EvalOut {
   if !digits_ok(src, t.span.start, t.span.end) { err_out(1) }
   else if (t.span.end - t.span.start) > 19 { err_out(5) }
   else {
      let f = fold_digits(src, t.span.start, t.span.end, 0);
      if f.err != 0 { err_out(f.err) } else { u8_guard(f.value, t.span.end, is_u8) }
   }
}

// ── the grammatical skip ──────────────────────────────────────────────────
// No name resolution, no values: the shape only. The skip accepts a
// syntactic SUPERSET of what eval accepts (the widening form anywhere, a
// trailing comma in an argument list), and eval decides. Refusals: -1 the
// shape, -2 the nesting envelope, -3 (skip_body only) lets > 4. A negative
// position in propagates as itself.

record Step { done: Bool, pos: Int }

fn skip_expr(src: Region, len: Int, pos: Int) -> Int = skip_expr_at(src, len, pos, 0)

// The skip cycle {skip_expr_at, skip_mul_at, skip_atom_at, skip_args_at,
// skip_arg}: one activation of each per nesting level, and the nesting
// guard makes 9 levels exact (paren depth 0..8), so the cycle turns at most
// 8 times past its first — rec<8>. Exactly one member declares it (E0901
// requires one, E0902 forbids it on the others).
fn rec<8> skip_expr_at(src: Region, len: Int, pos: Int, pd: Int) -> Int {
   if pos < 0 { pos }
   else {
      let l = skip_mul_at(src, len, pos, pd);
      if l < 0 { l }
      else {
         let t = Lexer::next_token(src, len, l);
         if is_add_op(op_char(src, t)) { skip_mul_at(src, len, t.span.end, pd) } else { l }
      }
   }
}

fn skip_mul_at(src: Region, len: Int, pos: Int, pd: Int) -> Int {
   if pos < 0 { pos }
   else {
      let l = skip_atom_at(src, len, pos, pd);
      if l < 0 { l }
      else {
         let t = Lexer::next_token(src, len, l);
         if is_mul_op(op_char(src, t)) { skip_atom_at(src, len, t.span.end, pd) } else { l }
      }
   }
}

// `NAME ')' '::' 'Int'` after an open paren — the widening form's tail, or
// -1 when the shape is an ordinary grouping.
fn skip_widen(src: Region, len: Int, pos: Int) -> Int {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) != 1 { 0 - 1 }
   else {
      let p1 = Expect::kind(src, len, t.span.end, 43);
      let p2 = Expect::kind(src, len, p1, 50);
      Expect::word(src, len, p2, "Int"::String)
   }
}

fn skip_atom_at(src: Region, len: Int, pos: Int, pd: Int) -> Int {
   if pos < 0 { pos }
   else {
      let t = Lexer::next_token(src, len, pos);
      let k = Lexer::kind_code(t.kind);
      if k == 2 { t.span.end }
      else if k == 1 {
         let t2 = Lexer::next_token(src, len, t.span.end);
         if Lexer::kind_code(t2.kind) != 42 { t.span.end }
         else if pd >= max_pd() { 0 - 2 }
         else { skip_args_at(src, len, t2.span.end, pd + 1) }
      }
      else if k == 42 {
         let w = skip_widen(src, len, t.span.end);
         if w >= 0 { w }
         else if pd >= max_pd() { 0 - 2 }
         else {
            let e = skip_expr_at(src, len, t.span.end, pd + 1);
            Expect::kind(src, len, e, 43)
         }
      }
      else { 0 - 1 }
   }
}

// One argument slot: the closing paren (done), or one expr and a comma
// (continue), or one expr and the closing paren (done).
fn skip_arg(src: Region, len: Int, pos: Int, pd: Int) -> Step {
   if pos < 0 { Step { done: true, pos: pos } }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) == 43 { Step { done: true, pos: t.span.end } }
      else {
         let e = skip_expr_at(src, len, pos, pd);
         if e < 0 { Step { done: true, pos: e } }
         else {
            let tn = Lexer::next_token(src, len, e);
            let kn = Lexer::kind_code(tn.kind);
            if kn == 53 { Step { done: false, pos: tn.span.end } }
            else if kn == 43 { Step { done: true, pos: tn.span.end } }
            else { Step { done: true, pos: 0 - 1 } }
         }
      }
   }
}

// At most four arguments are the shape; a fifth is not (-1). The four slots
// are written out, so an argument list costs ONE frame per nesting level.
fn skip_args_at(src: Region, len: Int, pos: Int, pd: Int) -> Int {
   let s0 = skip_arg(src, len, pos, pd);
   if s0.done { s0.pos }
   else {
      let s1 = skip_arg(src, len, s0.pos, pd);
      if s1.done { s1.pos }
      else {
         let s2 = skip_arg(src, len, s1.pos, pd);
         if s2.done { s2.pos }
         else {
            let s3 = skip_arg(src, len, s2.pos, pd);
            if s3.done { s3.pos } else { 0 - 1 }
         }
      }
   }
}

fn skip_body(src: Region, len: Int, pos: Int) -> Int = skip_lets(src, len, pos, 0)

// let* then the tail expr. Four lets are the shape, a fifth is -3. Five
// activations at most — rec<4>.
fn rec<4> skip_lets(src: Region, len: Int, pos: Int, nl: Int) -> Int {
   if pos < 0 { pos }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) != 128 { skip_expr(src, len, pos) }
      else if nl >= max_lets() { 0 - 3 }
      else {
         let pn = Expect::kind(src, len, t.span.end, 1);
         let pe = Expect::kind(src, len, pn, 59);
         let px = skip_expr(src, len, pe);
         let ps = Expect::kind(src, len, px, 52);
         if ps < 0 { ps } else { skip_lets(src, len, ps, nl + 1) }
      }
   }
}

// ── the scans: the source region IS the symbol table ──────────────────────

record ConstRef { found: Bool, bad: Bool, u8_typed: Bool, init: Int }

fn no_cref() -> ConstRef = ConstRef { found: false, bad: false, u8_typed: false, init: 0 }

fn bad_cref() -> ConstRef = ConstRef { found: false, bad: true, u8_typed: false, init: 0 }

fn find_const(src: Region, len: Int, sec: Int, sp: Span) -> ConstRef =
   const_scan(src, len, sec, sp, 0)

// Walk the const decls from the section start. Recognize refuses a program
// with more than 8 consts, so examining 8 and stopping is exact, not a
// truncation: a 9th decl cannot exist in an accepted program, and a scan
// that met one still returns a value rather than crashing.
fn rec<8> const_scan(src: Region, len: Int, pos: Int, sp: Span, k: Int) -> ConstRef {
   if k >= max_decls() { no_cref() }
   else {
      let kw = Expect::kind(src, len, pos, 111);
      if kw < 0 { no_cref() }
      else {
         let nt = Lexer::next_token(src, len, kw);
         if Lexer::kind_code(nt.kind) != 1 { bad_cref() }
         else {
            let pc = Expect::kind(src, len, nt.span.end, 51);
            let ti = Expect::word(src, len, pc, "Int"::String);
            let tu = Expect::word(src, len, pc, "u8"::String);
            let pt = if ti >= 0 { ti } else { tu };
            let pe = Expect::kind(src, len, pt, 59);
            if pe < 0 { bad_cref() }
            else {
               let px = skip_expr(src, len, pe);
               let ps = Expect::kind(src, len, px, 52);
               if ps < 0 { bad_cref() }
               else if Token::span_eq(src, sp.start, sp.end, nt.span.start, nt.span.end) {
                  ConstRef { found: true, bad: false, u8_typed: tu >= 0, init: pe }
               }
               else { const_scan(src, len, ps, sp, k + 1) }
            }
         }
      }
   }
}

// The position past the whole const section — where the fn decls begin.
// All consts precede all fns.
fn rec<8> skip_consts(src: Region, len: Int, pos: Int, k: Int) -> Int {
   if k >= max_decls() { pos }
   else {
      let kw = Expect::kind(src, len, pos, 111);
      if kw < 0 { pos }
      else {
         let pn = Expect::kind(src, len, kw, 1);
         let pc = Expect::kind(src, len, pn, 51);
         let ti = Expect::word(src, len, pc, "Int"::String);
         let tu = Expect::word(src, len, pc, "u8"::String);
         let pt = if ti >= 0 { ti } else { tu };
         let pe = Expect::kind(src, len, pt, 59);
         let px = skip_expr(src, len, pe);
         let ps = Expect::kind(src, len, px, 52);
         if ps < 0 { 0 - 1 } else { skip_consts(src, len, ps, k + 1) }
      }
   }
}

record Params { bad: Bool, n: Int, p0: Span, p1: Span, p2: Span, p3: Span, after: Int }

fn bad_params() -> Params =
   Params { bad: true, n: 0, p0: nil_span(), p1: nil_span(), p2: nil_span(), p3: nil_span(), after: 0 - 1 }

fn empty_params() -> Params =
   Params { bad: false, n: 0, p0: nil_span(), p1: nil_span(), p2: nil_span(), p3: nil_span(), after: 0 }

fn add_param(ps: Params, sp: Span) -> Params =
   Params {
      bad: false,
      n: ps.n + 1,
      p0: pick_span(ps.n, 0, sp, ps.p0),
      p1: pick_span(ps.n, 1, sp, ps.p1),
      p2: pick_span(ps.n, 2, sp, ps.p2),
      p3: pick_span(ps.n, 3, sp, ps.p3),
      after: ps.after,
   }

fn close_params(ps: Params, after: Int) -> Params =
   Params { bad: false, n: ps.n, p0: ps.p0, p1: ps.p1, p2: ps.p2, p3: ps.p3, after: after }

fn param_span(ps: Params, i: Int) -> Span {
   if i == 0 { ps.p0 }
   else if i == 1 { ps.p1 }
   else if i == 2 { ps.p2 }
   else { ps.p3 }
}

fn parse_params(src: Region, len: Int, pos: Int) -> Params =
   params_from(src, len, pos, empty_params())

// `[NAME ':' 'Int' (',' NAME ':' 'Int')*] ')'` from just after the open
// paren. Four params are the shape (Recognize refuses a fifth at the decl),
// so five activations at most — rec<4>.
fn rec<4> params_from(src: Region, len: Int, pos: Int, ac: Params) -> Params {
   if pos < 0 { bad_params() }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) == 43 { close_params(ac, t.span.end) }
      else if ac.n >= max_args() { bad_params() }
      else if Lexer::kind_code(t.kind) != 1 { bad_params() }
      else {
         let pc = Expect::kind(src, len, t.span.end, 51);
         let pt = Expect::word(src, len, pc, "Int"::String);
         if pt < 0 { bad_params() }
         else {
            let ac2 = add_param(ac, t.span);
            let tn = Lexer::next_token(src, len, pt);
            let kn = Lexer::kind_code(tn.kind);
            if kn == 53 { params_from(src, len, tn.span.end, ac2) }
            else if kn == 43 { close_params(ac2, tn.span.end) }
            else { bad_params() }
         }
      }
   }
}

record FnRef { found: Bool, bad: Bool, ps: Params, body: Int }

fn no_fref() -> FnRef = FnRef { found: false, bad: false, ps: empty_params(), body: 0 }

fn bad_fref() -> FnRef = FnRef { found: false, bad: true, ps: empty_params(), body: 0 }

fn find_fn(src: Region, len: Int, sec: Int, sp: Span) -> FnRef =
   fn_scan(src, len, skip_consts(src, len, sec, 0), sp, 0)

// Walk the fn decls past the const section. Recognize refuses more than 8
// fns, so 8 examined decls is exact — the same pigeonhole the call envelope
// rests on.
fn rec<8> fn_scan(src: Region, len: Int, pos: Int, sp: Span, k: Int) -> FnRef {
   if k >= max_decls() { no_fref() }
   else if pos < 0 { bad_fref() }
   else {
      let kw = Expect::kind(src, len, pos, 104);
      if kw < 0 { no_fref() }
      else {
         let nt = Lexer::next_token(src, len, kw);
         if Lexer::kind_code(nt.kind) != 1 { bad_fref() }
         else {
            let pl = Expect::kind(src, len, nt.span.end, 42);
            if pl < 0 { bad_fref() }
            else {
               let ps = parse_params(src, len, pl);
               if ps.bad { bad_fref() }
               else {
                  let pa = Expect::kind(src, len, ps.after, 57);
                  let pi = Expect::word(src, len, pa, "Int"::String);
                  let pb = Expect::kind(src, len, pi, 40);
                  if pb < 0 { bad_fref() }
                  else {
                     let pe = skip_body(src, len, pb);
                     let pr = Expect::kind(src, len, pe, 41);
                     if pr < 0 { bad_fref() }
                     else if Token::span_eq(src, sp.start, sp.end, nt.span.start, nt.span.end) {
                        FnRef { found: true, bad: false, ps: ps, body: pb }
                     }
                     else { fn_scan(src, len, pr, sp, k + 1) }
                  }
               }
            }
         }
      }
   }
}

// ── one visibility set, no shadowing (Law 2) ──────────────────────────────

fn name_declared(src: Region, len: Int, sec: Int, sp: Span) -> Bool =
   find_const(src, len, sec, sp).found || find_fn(src, len, sec, sp).found

fn dup_binding(src: Region, len: Int, cx: Cx, sp: Span) -> Bool =
   (frame_index(src, cx.fr, sp) >= 0) || name_declared(src, len, cx.sec, sp)

fn param_pair_dup(src: Region, ps: Params, i: Int, j: Int) -> Bool {
   if ps.n <= j { false }
   else {
      let a = param_span(ps, i);
      let b = param_span(ps, j);
      Token::span_eq(src, a.start, a.end, b.start, b.end)
   }
}

fn param_declared(src: Region, len: Int, sec: Int, ps: Params, i: Int) -> Bool {
   if ps.n <= i { false } else { name_declared(src, len, sec, param_span(ps, i)) }
}

// A param may not repeat another param, a const, or a fn.
fn params_dup(src: Region, len: Int, sec: Int, ps: Params) -> Bool {
   let a = (param_pair_dup(src, ps, 0, 1) || param_pair_dup(src, ps, 0, 2)) || param_pair_dup(src, ps, 0, 3);
   let b = (param_pair_dup(src, ps, 1, 2) || param_pair_dup(src, ps, 1, 3)) || param_pair_dup(src, ps, 2, 3);
   let c = (param_declared(src, len, sec, ps, 0) || param_declared(src, len, sec, ps, 1))
      || (param_declared(src, len, sec, ps, 2) || param_declared(src, len, sec, ps, 3));
   (a || b) || c
}

// ── the evaluator ─────────────────────────────────────────────────────────

record Args { err: Int, done: Bool, n: Int, a0: Int, a1: Int, a2: Int, a3: Int, after: Int }

record ArgStep { err: Int, done: Bool, has: Bool, value: Int, after: Int }

record Widen { found: Bool, name: Span, after: Int }

fn no_args() -> Args =
   Args { err: 0, done: false, n: 0, a0: 0, a1: 0, a2: 0, a3: 0, after: 0 }

fn push_arg(ac: Args, s: ArgStep) -> Args {
   if s.err != 0 { Args { err: s.err, done: true, n: 0, a0: 0, a1: 0, a2: 0, a3: 0, after: 0 } }
   else {
      Args {
         err: 0,
         done: s.done,
         n: if s.has { ac.n + 1 } else { ac.n },
         a0: pick(ac.n, 0, s.value, ac.a0),
         a1: pick(ac.n, 1, s.value, ac.a1),
         a2: pick(ac.n, 2, s.value, ac.a2),
         a3: pick(ac.n, 3, s.value, ac.a3),
         after: s.after,
      }
   }
}

fn arg_value(ac: Args, i: Int) -> Int {
   if i == 0 { ac.a0 }
   else if i == 1 { ac.a1 }
   else if i == 2 { ac.a2 }
   else { ac.a3 }
}

// The callee's frame: exactly the param bindings, in declaration order.
fn build_frame(ps: Params, ac: Args) -> Slots {
   let f0 = empty_frame();
   let f1 = if ps.n > 0 { bind(f0, param_span(ps, 0), arg_value(ac, 0)) } else { f0 };
   let f2 = if ps.n > 1 { bind(f1, param_span(ps, 1), arg_value(ac, 1)) } else { f1 };
   let f3 = if ps.n > 2 { bind(f2, param_span(ps, 2), arg_value(ac, 2)) } else { f2 };
   if ps.n > 3 { bind(f3, param_span(ps, 3), arg_value(ac, 3)) } else { f3 }
}

// `'(' NAME ')' '::' 'Int'` — the u8-const widening, told from a grouping by
// lookahead alone. `pos` is just after the open paren.
fn widen_head(src: Region, len: Int, pos: Int) -> Widen {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) != 1 { Widen { found: false, name: nil_span(), after: 0 } }
   else {
      let p1 = Expect::kind(src, len, t.span.end, 43);
      let p2 = Expect::kind(src, len, p1, 50);
      let p3 = Expect::word(src, len, p2, "Int"::String);
      if p3 < 0 { Widen { found: false, name: nil_span(), after: 0 } }
      else { Widen { found: true, name: t.span, after: p3 } }
   }
}

// The eval cycle {eval_expr_at, eval_mul_at, eval_atom_at, eval_const_at,
// eval_call_at, collect_args, eval_arg_at, eval_body_at}. Its price is
// Σ(member frames) × (N + 1), so N + 1 is the greatest number of turns any
// one member takes on a single path:
//
//    (max_pd + 1)      = 9   nesting levels inside ONE expression
//  × (max_chain + 1)   = 9   the expression plus 8 const-init expressions
//  × (max_call + 1)    = 9   the body plus 8 nested callee bodies
//  ────────────────────────
//    729 turns         ⇒  rec<728>
//
// Every guard — err 8, err 6, err 10 — fires strictly inside its factor, so
// no input reaches the reservation.
fn rec<728> eval_expr_at(src: Region, len: Int, pos: Int, cx: Cx) -> EvalOut {
   let l = eval_mul_at(src, len, pos, cx);
   if l.err != 0 { l }
   else {
      let t = Lexer::next_token(src, len, l.after);
      let op = op_char(src, t);
      if !is_add_op(op) { l }
      else {
         let r = eval_mul_at(src, len, t.span.end, cx);
         if r.err != 0 { r } else { apply_add(op, l.value, r.value, r.after, cx.is_u8) }
      }
   }
}

fn eval_mul_at(src: Region, len: Int, pos: Int, cx: Cx) -> EvalOut {
   let l = eval_atom_at(src, len, pos, cx);
   if l.err != 0 { l }
   else {
      let t = Lexer::next_token(src, len, l.after);
      let op = op_char(src, t);
      if !is_mul_op(op) { l }
      else {
         let r = eval_atom_at(src, len, t.span.end, cx);
         if r.err != 0 { r } else { apply_mul(op, l.value, r.value, r.after, cx.is_u8) }
      }
   }
}

fn eval_atom_at(src: Region, len: Int, pos: Int, cx: Cx) -> EvalOut {
   let t = Lexer::next_token(src, len, pos);
   let k = Lexer::kind_code(t.kind);
   if k == 2 { eval_int_lit(src, t, cx.is_u8) }
   else if k == 1 {
      let t2 = Lexer::next_token(src, len, t.span.end);
      if Lexer::kind_code(t2.kind) == 42 {
         if !cx.in_fn { err_out(1) }
         else if cx.pd >= max_pd() { err_out(8) }
         else {
            let fr = find_fn(src, len, cx.sec, t.span);
            if fr.bad { err_out(1) }
            else if !fr.found { err_out(1) }
            else { eval_call_at(src, len, t2.span.end, deeper(cx), fr) }
         }
      }
      else {
         let i = frame_index(src, cx.fr, t.span);
         if i >= 0 { ok_out(slot_value(cx.fr, i), t.span.end) }
         else {
            let r = eval_const_at(src, len, cx, t.span);
            if r.err != 0 { r } else { ok_out(r.value, t.span.end) }
         }
      }
   }
   else if k == 42 {
      let w = widen_head(src, len, t.span.end);
      if w.found {
         if cx.is_u8 { err_out(1) }
         else {
            let r = eval_const_at(src, len, u8_cx(cx), w.name);
            if r.err != 0 { r } else { ok_out(r.value, w.after) }
         }
      }
      else if cx.pd >= max_pd() { err_out(8) }
      else {
         let inner = eval_expr_at(src, len, t.span.end, deeper(cx));
         if inner.err != 0 { inner }
         else {
            let pr = Expect::kind(src, len, inner.after, 43);
            if pr < 0 { err_out(1) } else { ok_out(inner.value, pr) }
         }
      }
   }
   else { err_out(1) }
}

// A const reference. The declared type must be exactly the context's: an
// Int const matches a bare name in an Int context, a u8 const matches the
// widening's operand and a u8 context — over-cover is as wrong as
// under-cover (Law 4). `after` is the caller's to set; the value is the
// initializer's.
fn eval_const_at(src: Region, len: Int, cx: Cx, sp: Span) -> EvalOut {
   if cx.chain >= max_chain() { err_out(6) }
   else {
      let cr = find_const(src, len, cx.sec, sp);
      if cr.bad { err_out(1) }
      else if !cr.found { err_out(1) }
      else if cr.u8_typed != cx.is_u8 { err_out(1) }
      else { eval_expr_at(src, len, cr.init, const_cx(cx)) }
   }
}

// One argument slot, evaluated in the CALLER's context.
fn eval_arg_at(src: Region, len: Int, pos: Int, cx: Cx) -> ArgStep {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) == 43 { ArgStep { err: 0, done: true, has: false, value: 0, after: t.span.end } }
   else {
      let v = eval_expr_at(src, len, pos, cx);
      if v.err != 0 { ArgStep { err: v.err, done: true, has: false, value: 0, after: 0 } }
      else {
         let tn = Lexer::next_token(src, len, v.after);
         let kn = Lexer::kind_code(tn.kind);
         if kn == 53 { ArgStep { err: 0, done: false, has: true, value: v.value, after: tn.span.end } }
         else if kn == 43 { ArgStep { err: 0, done: true, has: true, value: v.value, after: tn.span.end } }
         else { ArgStep { err: 1, done: true, has: false, value: 0, after: 0 } }
      }
   }
}

// Arguments left to right. Four slots are the shape; a fifth is not (err 1).
// Written out, so an argument list costs ONE frame per nesting level.
fn collect_args(src: Region, len: Int, pos: Int, cx: Cx) -> Args {
   let a0 = push_arg(no_args(), eval_arg_at(src, len, pos, cx));
   if a0.done { a0 }
   else {
      let a1 = push_arg(a0, eval_arg_at(src, len, a0.after, cx));
      if a1.done { a1 }
      else {
         let a2 = push_arg(a1, eval_arg_at(src, len, a1.after, cx));
         if a2.done { a2 }
         else {
            let a3 = push_arg(a2, eval_arg_at(src, len, a2.after, cx));
            if a3.done { a3 }
            else { Args { err: 1, done: true, n: 0, a0: 0, a1: 0, a2: 0, a3: 0, after: 0 } }
         }
      }
   }
}

// A call: the args in the caller's context, then the callee body with a
// fresh frame of exactly those param bindings. `pos` is just after the
// call's open paren, `cx` already one nesting deeper.
fn eval_call_at(src: Region, len: Int, pos: Int, cx: Cx, fr: FnRef) -> EvalOut {
   let ac = collect_args(src, len, pos, cx);
   if ac.err != 0 { err_out(ac.err) }
   else if ac.n != fr.ps.n { err_out(11) }
   else if cx.call >= max_call() { err_out(10) }
   else if params_dup(src, len, cx.sec, fr.ps) { err_out(9) }
   else {
      let r = eval_body_at(src, len, fr.body, callee_cx(cx, build_frame(fr.ps, ac)), 0);
      if r.err != 0 { r } else { ok_out(r.value, ac.after) }
   }
}

// `('let' NAME '=' expr ';')* expr` — lets bind in order, four at most.
fn eval_body_at(src: Region, len: Int, pos: Int, cx: Cx, nl: Int) -> EvalOut {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) != 128 { eval_expr_at(src, len, pos, cx) }
   else if nl >= max_lets() { err_out(14) }
   else {
      let nm = Lexer::next_token(src, len, t.span.end);
      if Lexer::kind_code(nm.kind) != 1 { err_out(1) }
      else {
         let pe = Expect::kind(src, len, nm.span.end, 59);
         if pe < 0 { err_out(1) }
         else {
            let v = eval_expr_at(src, len, pe, cx);
            if v.err != 0 { v }
            else {
               let ps = Expect::kind(src, len, v.after, 52);
               if ps < 0 { err_out(1) }
               else if dup_binding(src, len, cx, nm.span) { err_out(9) }
               else { eval_body_at(src, len, ps, with_bind(cx, nm.span, v.value), nl + 1) }
            }
         }
      }
   }
}

// ── the public surface ────────────────────────────────────────────────────

fn eval_const_init(src: Region, len: Int, pos: Int, sec: Int, u8_typed: Bool) -> EvalOut =
   eval_expr_at(src, len, pos, top_cx(sec, u8_typed, false))

fn eval_fn_body(src: Region, len: Int, pos: Int, sec: Int) -> EvalOut =
   eval_body_at(src, len, pos, top_cx(sec, false, true), 0)

// ── tests — the machine's word (Law 3) ────────────────────────────────────
// Byte offsets are computed, never counted: the prefix through a
// construct's start IS its position, so `Bytes::str_len` of that prefix is
// the offset the cell passes in. The programs are spelled without optional
// spacing — a string literal of the bootstrap stays inside its size class.

fn eval_str(s: String) -> EvalOut =
   eval_const_init(Bytes::of_str(s), Bytes::str_len(s), 0, 0, false)

fn eval_u8_str(s: String) -> EvalOut =
   eval_const_init(Bytes::of_str(s), Bytes::str_len(s), 0, 0, true)

// A body with no decl section: the scans start at 0 and find none.
fn body_str(s: String) -> EvalOut =
   eval_fn_body(Bytes::of_str(s), Bytes::str_len(s), 0, 0)

// A whole program: `sec` is the position after `mod Main`, `pos` the
// position after the body's open brace — the length of `head`.
fn prog_out(prog: String, head: String) -> EvalOut =
   eval_fn_body(Bytes::of_str(prog), Bytes::str_len(prog), Bytes::str_len(head),
      Bytes::str_len("mod Main"::String))

test fn addition_holds_its_boundary_both_directions() -> Unit {
   let lo = eval_str("9223372036854775807 + 0"::String);
   let hi = eval_str("9223372036854775807 + 1"::String);
   Assert::check(lo.err == 0 && lo.value == max_int(), "MAX + 0 is exactly MAX");
   Assert::check(hi.err == 5, "MAX + 1 leaves the word");
}

test fn subtraction_holds_its_boundary_both_directions() -> Unit {
   let lo = eval_str("((0 - 9223372036854775807) - 1) - 0"::String);
   let hi = eval_str("((0 - 9223372036854775807) - 1) - 1"::String);
   Assert::check(lo.err == 0 && lo.value == min_int(), "MIN - 0 is exactly MIN");
   Assert::check(hi.err == 5, "MIN - 1 leaves the word");
}

test fn multiplication_holds_all_four_sign_quadrants() -> Unit {
   let pp_ok = eval_str("3037000499 * 3037000499"::String);
   let pp_no = eval_str("3037000500 * 3037000500"::String);
   let np_ok = eval_str("(0 - 4611686018427387904) * 2"::String);
   let np_no = eval_str("(0 - 4611686018427387905) * 2"::String);
   Assert::check(pp_ok.err == 0, "the largest square inside the word is inside it");
   Assert::check(pp_no.err == 5, "one more leaves the word");
   Assert::check(np_ok.err == 0 && np_ok.value == min_int(), "MIN is reachable by a product");
   Assert::check(np_no.err == 5, "one step past MIN leaves the word");
}

test fn multiplication_by_minus_one_is_checked_both_orders() -> Unit {
   let a = eval_str("((0 - 9223372036854775807) - 1) * (0 - 1)"::String);
   let b = eval_str("(0 - 1) * ((0 - 9223372036854775807) - 1)"::String);
   let c = eval_str("(0 - 3) * (0 - 3)"::String);
   let d = eval_str("2 * (0 - 3)"::String);
   Assert::check(a.err == 5, "MIN * -1 leaves the word");
   Assert::check(b.err == 5, "-1 * MIN leaves the word, the other order too");
   Assert::check(c.err == 0 && c.value == 9, "a negative pair multiplies to a positive");
   Assert::check(d.err == 0 && d.value == (0 - 6), "a mixed pair multiplies to a negative");
}

test fn a_zero_divisor_is_its_own_refusal() -> Unit {
   let q = eval_str("1 / 0"::String);
   let r = eval_str("1 % 0"::String);
   Assert::check(q.err == 4, "division by zero names the divisor law");
   Assert::check(r.err == 4, "remainder by zero names the divisor law");
}

test fn the_one_trapping_quotient_is_refused_as_overflow() -> Unit {
   let q = eval_str("((0 - 9223372036854775807) - 1) / (0 - 1)"::String);
   let r = eval_str("((0 - 9223372036854775807) - 1) % (0 - 1)"::String);
   Assert::check(q.err == 5, "MIN / -1 has no representable quotient");
   Assert::check(r.err == 5, "MIN % -1 is refused with it");
}

test fn division_truncates_toward_zero_and_remainder_takes_the_dividend() -> Unit {
   let q = eval_str("(0 - 7) / 2"::String);
   let r = eval_str("(0 - 7) % 2"::String);
   Assert::check(q.err == 0 && q.value == (0 - 3), "-7 / 2 truncates toward zero");
   Assert::check(r.err == 0 && r.value == (0 - 1), "-7 % 2 takes the dividend's sign");
}

test fn the_literal_fold_stops_exactly_at_the_word() -> Unit {
   let ok = eval_str("9223372036854775807"::String);
   let over = eval_str("9223372036854775808"::String);
   Assert::check(ok.err == 0 && ok.value == max_int(), "the 19-digit maximum folds");
   Assert::check(over.err == 5, "one more leaves the word during the fold");
}

test fn twenty_digits_never_fit_and_a_non_digit_is_not_the_shape() -> Unit {
   let wide = eval_str("12345678901234567890"::String);
   let hex = eval_str("0x2a"::String);
   Assert::check(wide.err == 5, "every 20-digit decimal exceeds the word");
   Assert::check(hex.err == 1, "an int literal is decimal digits only");
}

test fn the_u8_law_binds_every_literal_and_every_intermediate() -> Unit {
   let ok = eval_u8_str("255"::String);
   let over = eval_u8_str("256"::String);
   let mid = eval_u8_str("100 * 3"::String);
   let neg = eval_u8_str("3 - 7"::String);
   Assert::check(ok.err == 0 && ok.value == 255, "255 is the u8 ceiling");
   Assert::check(over.err == 3, "256 is outside the u8 range");
   Assert::check(mid.err == 3, "an intermediate of 300 is outside it too");
   Assert::check(neg.err == 3, "a negative intermediate is outside it as well");
}

test fn a_const_initializer_has_no_calls() -> Unit {
   let o = eval_str("f(1)"::String);
   Assert::check(o.err == 1, "a call is not a const initializer's shape");
}

test fn the_nesting_envelope_is_exact_at_eight() -> Unit {
   let ok = eval_str("((((((((1))))))))"::String);
   let over = eval_str("(((((((((1)))))))))"::String);
   Assert::check(ok.err == 0 && ok.value == 1, "eight nestings are the envelope");
   Assert::check(over.err == 8, "a ninth nesting names the paren law");
}

test fn a_const_chain_folds_through_the_section_scan() -> Unit {
   let prog = "mod Main\nconst A:Int=2;\nconst B:Int=A*3;\nfn m()->Int{B+1}"::String;
   let head = "mod Main\nconst A:Int=2;\nconst B:Int=A*3;\nfn m()->Int{"::String;
   let o = prog_out(prog, head);
   Assert::check(o.err == 0, "the chain resolves by re-scanning the section");
   Assert::check(o.value == 7, "A * 3 then + 1 is 7");
}

test fn a_const_cycle_is_caught_by_the_chain_envelope() -> Unit {
   let prog = "mod Main\nconst A:Int=B;\nconst B:Int=A;\nfn m()->Int{A}"::String;
   let head = "mod Main\nconst A:Int=B;\nconst B:Int=A;\nfn m()->Int{"::String;
   Assert::check(prog_out(prog, head).err == 6, "a ninth link must revisit a const");
}

test fn an_unknown_name_is_a_shape_refusal() -> Unit {
   let prog = "mod Main\nconst A:Int=2;\nfn m()->Int{Z}"::String;
   let head = "mod Main\nconst A:Int=2;\nfn m()->Int{"::String;
   Assert::check(prog_out(prog, head).err == 1, "a name with no declaration is not the shape");
}

test fn the_widening_form_pairs_with_the_u8_declaration_exactly() -> Unit {
   let up = "mod Main\nconst E:u8=250+5;\nfn m()->Int{(E)::Int}"::String;
   let uph = "mod Main\nconst E:u8=250+5;\nfn m()->Int{"::String;
   let bad = "mod Main\nconst C:Int=42;\nfn m()->Int{(C)::Int}"::String;
   let badh = "mod Main\nconst C:Int=42;\nfn m()->Int{"::String;
   let a = prog_out(up, uph);
   Assert::check(a.err == 0 && a.value == 255, "the initializer folds under the u8 law");
   Assert::check(prog_out(bad, badh).err == 1, "an Int const is already the exit width");
}

test fn the_widening_carries_the_u8_law_into_the_initializer() -> Unit {
   let prog = "mod Main\nconst E:u8=250+6;\nfn m()->Int{(E)::Int}"::String;
   let head = "mod Main\nconst E:u8=250+6;\nfn m()->Int{"::String;
   Assert::check(prog_out(prog, head).err == 3, "256 is outside the u8 range, named or not");
}

test fn a_bare_u8_const_needs_the_widening() -> Unit {
   let prog = "mod Main\nconst E:u8=42;\nfn m()->Int{E}"::String;
   let head = "mod Main\nconst E:u8=42;\nfn m()->Int{"::String;
   Assert::check(prog_out(prog, head).err == 1, "a bare u8 name is not an Int-context value");
}

test fn lets_bind_in_order_inside_a_body() -> Unit {
   let o = body_str("let a=3;let b=4;a*b"::String);
   Assert::check(o.err == 0 && o.value == 12, "both lets are visible to the tail");
}

test fn a_body_with_a_let_and_a_call_folds_to_one_number() -> Unit {
   let prog = "mod Main\nfn d(x:Int)->Int{x*2}\nfn m()->Int{let a=3;d(a)}"::String;
   let head = "mod Main\nfn d(x:Int)->Int{x*2}\nfn m()->Int{"::String;
   let o = prog_out(prog, head);
   Assert::check(o.err == 0, "the callee resolves by scanning the fn decls");
   Assert::check(o.value == 6, "d(3) is 6");
}

test fn a_call_binds_its_arguments_left_to_right() -> Unit {
   let prog = "mod Main\nfn s(x:Int,y:Int)->Int{x-y}\nfn m()->Int{s(10,4)}"::String;
   let head = "mod Main\nfn s(x:Int,y:Int)->Int{x-y}\nfn m()->Int{"::String;
   let o = prog_out(prog, head);
   Assert::check(o.err == 0 && o.value == 6, "the first argument is the first param");
}

test fn an_arity_mismatch_is_refused_in_both_directions() -> Unit {
   let few = "mod Main\nfn a(x:Int,y:Int)->Int{x+y}\nfn m()->Int{a(1)}"::String;
   let fewh = "mod Main\nfn a(x:Int,y:Int)->Int{x+y}\nfn m()->Int{"::String;
   let many = "mod Main\nfn o(x:Int)->Int{x}\nfn m()->Int{o(1,2)}"::String;
   let manyh = "mod Main\nfn o(x:Int)->Int{x}\nfn m()->Int{"::String;
   Assert::check(prog_out(few, fewh).err == 11, "too few arguments is not the arity");
   Assert::check(prog_out(many, manyh).err == 11, "too many is not the arity either");
}

test fn a_let_may_not_repeat_a_param() -> Unit {
   let prog = "mod Main\nfn f(a:Int)->Int{let a=1;a}\nfn m()->Int{f(2)}"::String;
   let head = "mod Main\nfn f(a:Int)->Int{let a=1;a}\nfn m()->Int{"::String;
   Assert::check(prog_out(prog, head).err == 9, "one visibility set: no shadowing");
}

test fn a_let_may_not_repeat_a_declared_name() -> Unit {
   let prog = "mod Main\nconst C:Int=1;\nfn m()->Int{let C=2;C}"::String;
   let head = "mod Main\nconst C:Int=1;\nfn m()->Int{"::String;
   Assert::check(prog_out(prog, head).err == 9, "a let may not shadow a const either");
}

test fn the_let_envelope_is_exact_at_four() -> Unit {
   let ok = body_str("let a=1;let b=1;let c=1;let d=1;d"::String);
   let over = body_str("let a=1;let b=1;let c=1;let d=1;let e=1;e"::String);
   Assert::check(ok.err == 0 && ok.value == 1, "four lets are the envelope");
   Assert::check(over.err == 14, "a fifth let names the let law");
}

test fn recursion_is_stopped_by_the_call_envelope_not_by_the_stack() -> Unit {
   let prog = "mod Main\nfn f(x:Int)->Int{f(x)}\nfn m()->Int{f(1)}"::String;
   let head = "mod Main\nfn f(x:Int)->Int{f(x)}\nfn m()->Int{"::String;
   Assert::check(prog_out(prog, head).err == 10, "a ninth nested call must revisit a fn");
}

test fn the_skip_agrees_with_the_eval_on_where_an_expression_ends() -> Unit {
   let s = "1 + 2 * 3"::String;
   let src = Bytes::of_str(s);
   let n = Bytes::str_len(s);
   let e = eval_const_init(src, n, 0, 0, false);
   Assert::check(e.err == 0 && e.value == 7, "one op per level: 1 + (2 * 3)");
   Assert::check(skip_expr(src, n, 0) == e.after, "the skip lands where the eval landed");
}

test fn a_same_precedence_chain_simply_stops() -> Unit {
   let s = "1 + 2 + 3"::String;
   let src = Bytes::of_str(s);
   let o = eval_const_init(src, Bytes::str_len(s), 0, 0, false);
   Assert::check(o.err == 0 && o.value == 3, "the second + is not this grammar's");
   Assert::check(o.after == 5, "the walk stops before it, leaving the position");
}

test fn the_skip_propagates_a_negative_position_and_names_its_envelope() -> Unit {
   let s = "(((((((((1)))))))))"::String;
   let src = Bytes::of_str(s);
   let n = Bytes::str_len(s);
   Assert::check(skip_expr(src, n, 0 - 1) == (0 - 1), "-1 stays -1 through the skip");
   Assert::check(skip_expr(src, n, 0) == (0 - 2), "a ninth nesting is the skip's envelope");
}

test fn the_body_skip_names_its_let_envelope() -> Unit {
   let s = "let a=1;let b=1;let c=1;let d=1;let e=1;e"::String;
   let src = Bytes::of_str(s);
   Assert::check(skip_body(src, Bytes::str_len(s), 0) == (0 - 3), "a fifth let is the refusal");
}

test fn the_body_skip_ends_at_the_tail_not_at_the_brace() -> Unit {
   let s = "let a = 1; a }"::String;
   let head = "let a = 1; a"::String;
   let src = Bytes::of_str(s);
   Assert::check(skip_body(src, Bytes::str_len(s), 0) == Bytes::str_len(head),
      "the closing brace is the caller's");
}
