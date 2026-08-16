mod Eval

// The constant-expression evaluator of ckc.ck. Every number this module
// produces is a number the compiler computes from source (Law 1): there is
// no token buffer and no node arena. The call stack IS the traversal, every
// intermediate lives in a frame the compiler placed, and every name
// resolves in the ONE coherence table `register` builds in one walk
// (Table.ckh) — a row, never a rescan.
//
// The grammar (ONE operator per level; a same-precedence chain does not
// parse — the walk simply stops, which is E0146's law made structural):
//
//    expr  := mul (('+' | '-') mul)?
//    mul   := atom (('*' | '/' | '%') atom)?
//    atom  := int_lit
//           | NAME                             value ref
//           | NAME '(' [expr (',' expr)*] ')'  call (fn bodies only)
//           | qcall                            qualified call   (SKIP ONLY)
//           | NAME '{' NAME ':' atom ',' NAME ':' atom '}'
//                                              plex literal     (SKIP ONLY)
//           | '(' inner ')' '::' tyword        the ascription atom
//           | '(' expr ')'
//           | 'if' cond '{' expr '}' 'else' arm       (fn bodies only)
//    qcall := NAME '::' NAME '(' [expr (',' expr)*] ')'
//    inner := NAME | qcall                      the qcall inner: SKIP ONLY
//    tyword:= 'Int' | 'usize'                   `usize`:         SKIP ONLY
//    arm   := '{' expr '}' | 'if' cond '{' expr '}' 'else' arm
//    cond  := cand ('||' cand)?
//    cand  := cprim ('&&' cprim)?
//    cprim := '!' tatom | expr cmpop expr | tatom
//    tatom := 'true' | 'false' | NAME | '(' cond ')'
//    cmpop := '<' | '<=' | '>' | '>=' | '==' | '!='
//    body  := ('let' NAME '=' expr ';')* [qcall ';'] expr
//                                              the statement:   SKIP ONLY
//
// SKIP ONLY names the grammatical skip's declared SUPERSET, not this
// module's value world: the four marked productions are the input idiom —
// a carve, a plex over it, a read, a byte, a release — every one of them a
// RUNTIME construct, and this module folds none of them. Each is err 1
// here, which is the verdict pass 1's skip carried before the productions
// grew, so no program's verdict moves: eval never runs on a program the
// skip refused. The module that reads them is Gen, and it reads them
// through this module's own registry lookups.
//
// `!` takes a truth ATOM and never a bare comparison: the prefix binds
// tighter than every infix, so `!1 < 2` is not a shape and `!(1 < 2)` spells
// the nesting. `!!` is not a shape either — one `!` per truth atom, and
// `!(!x)` spells that nesting too.
//
// A declared type belongs to exactly ONE class and the class chooses the
// initializer grammar — a class crossing is a shape refusal, never a
// conversion (Law 4):
//
//    NUMBER  i64/Int i8 i16 i32 u8 u16/Size u32 byte bit       `expr` above
//    TRUTH   Bool                     truth := 'true' | 'false' | NAME
//    TEXT    Char                     text  := char_lit | NAME
//
// THE TRUTH ALGEBRA IS A FN BODY'S. `if`, the comparisons, `&&`, `||` and
// `!` reach the grammar through `atom` and nowhere else: a Bool const
// initializer is exactly `truth` above, and an `if` in one is err 1 by the
// same in_fn law that refuses a call there.
//
// A choice folds ONE side. The condition folds; the SELECTED branch folds;
// the UNSELECTED branch and the short-circuited operand are judged by SHAPE
// alone — the skip walks them and their value is never computed, which is
// the law an uncalled fn body already keeps. So a dead `1 / 0` is a number
// nobody divided, and a dead `{ true }` is the skip's declared superset.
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
// A "nesting" is a paren, a call's argument list, an `if` (its condition and
// both of its branches stand one level deeper), each `else if` arm, or a
// truth grouping `'(' cond ')'`. The call's parentheses ARE parentheses and
// so are the truth grouping's, so ONE number bounds every descent inside one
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
//     3  value outside its declared width  8  paren depth > 8
//     4  divisor is zero                   9  duplicate name
//     5  Int overflow                     10  call chain > 8
//    11  arity mismatch                   14  lets > 4
//
// Kind codes are Lexer::kind_code's published table: 1 Ident, 2 IntLit,
// 5 CharLit, 7 Glyph, 40 '{', 41 '}', 42 '(', 43 ')', 48 '<', 49 '>',
// 50 '::', 51 ':', 52 ';', 53 ',', 57 '->', 59 '=', 98 Eof, 101 KwMod,
// 104 KwFn, 111 KwConst, 128 KwLet, 136 KwIf, 137 KwElse, 140 KwTrue,
// 141 KwFalse.
//
// `<` and `>` carry kinds of their own (48, 49); `<=` `>=` `==` `!=` `&&`
// `||` are two-byte Glyphs and `!` a one-byte one, so every comparison and
// every truth operator is read off kind 7's bytes or off 48/49.

// ── the declared numbers ──────────────────────────────────────────────────
// Every named number is a const — the one spelling the whole compiler now
// uses (Lexer.ckh MAX_SOURCE, Main.ck ELF_CARVE/PLEX_SIZE; Law 2). These
// were fns while a const under a body operator was the bootstrap's T4
// residue; that residue is PAID (the const-ref typing fix, 70ac5247), and
// the fn spelling retired with it.

// EVERY declared number of this module is Eval.ckh's, and ONLY Eval.ckh's:
// the five expression envelopes (MAX_PD, MAX_CHAIN, MAX_CALL, MAX_LETS,
// MAX_ARGS) and the parameter cap (MAX_PARAMS). The const and fn caps are
// the coherence table's capacity and stand in Table.ckh with it; the fold
// word's two boundaries stand there too, because the fold word IS `i64` and
// they are that leaf's own declared bounds. This module's guards and
// pigeonhole theorems, Recognize's guards, and the emitter's proofs all read
// ONE declaration each (a 9th const link must revisit a const because
// Table::MAX_CONSTS bounds the section; an emitted call tree is acyclic
// because MAX_CALL does). No copy anywhere, because nothing would bind a
// copy equal (probe: a header and an impl DISAGREEING on a const still check
// clean — two spellings drift silently, so the second spelling may not
// exist).

// ── outcomes ──────────────────────────────────────────────────────────────

fn ok_out(v: Int, after: Int) -> EvalOut = EvalOut { err: 0, value: v, after: after }

fn err_out(e: Int) -> EvalOut = EvalOut { err: e, value: 0, after: 0 }

// ── the frame: 4 params + 4 lets, fixed slots, read by an if-chain ────────
// One visibility set, no shadowing (Law 2): a binding's spelling is unique
// across the frame, the consts and the fns, so slot order IS binding order
// and the first match is the only match.

fn nil_span() -> Span = Span { start: 0, end: 0 }

fn empty_frame() -> Slots =
   Slots {
      n: 0,
      n0: nil_span(), v0: 0, r0: 0 - 1,
      n1: nil_span(), v1: 0, r1: 0 - 1,
      n2: nil_span(), v2: 0, r2: 0 - 1,
      n3: nil_span(), v3: 0, r3: 0 - 1,
      n4: nil_span(), v4: 0, r4: 0 - 1,
      n5: nil_span(), v5: 0, r5: 0 - 1,
      n6: nil_span(), v6: 0, r6: 0 - 1,
      n7: nil_span(), v7: 0, r7: 0 - 1,
   }

fn pick(i: Int, w: Int, nv: Int, ov: Int) -> Int = if i == w { nv } else { ov }

fn pick_span(i: Int, w: Int, nv: Span, ov: Span) -> Span = if i == w { nv } else { ov }

// The frame with one more binding. Slot `f.n` takes it; every other slot is
// carried unchanged. Nothing allocates: the result is a value the caller's
// frame already holds room for.
//
// `r` is the binding's ONE fact of kind: -1 says the binding is a NUMBER
// and `v` is that number; a row index says the binding is a value of THAT
// record row and `v` is where its literal's field list stands. A binding
// carries WHERE, never a copy — the same law the table's rows keep.
fn bind_slot(f: Slots, sp: Span, v: Int, r: Int) -> Slots =
   Slots {
      n: f.n + 1,
      n0: pick_span(f.n, 0, sp, f.n0), v0: pick(f.n, 0, v, f.v0), r0: pick(f.n, 0, r, f.r0),
      n1: pick_span(f.n, 1, sp, f.n1), v1: pick(f.n, 1, v, f.v1), r1: pick(f.n, 1, r, f.r1),
      n2: pick_span(f.n, 2, sp, f.n2), v2: pick(f.n, 2, v, f.v2), r2: pick(f.n, 2, r, f.r2),
      n3: pick_span(f.n, 3, sp, f.n3), v3: pick(f.n, 3, v, f.v3), r3: pick(f.n, 3, r, f.r3),
      n4: pick_span(f.n, 4, sp, f.n4), v4: pick(f.n, 4, v, f.v4), r4: pick(f.n, 4, r, f.r4),
      n5: pick_span(f.n, 5, sp, f.n5), v5: pick(f.n, 5, v, f.v5), r5: pick(f.n, 5, r, f.r5),
      n6: pick_span(f.n, 6, sp, f.n6), v6: pick(f.n, 6, v, f.v6), r6: pick(f.n, 6, r, f.r6),
      n7: pick_span(f.n, 7, sp, f.n7), v7: pick(f.n, 7, v, f.v7), r7: pick(f.n, 7, r, f.r7),
   }

fn bind(f: Slots, sp: Span, v: Int) -> Slots = bind_slot(f, sp, v, 0 - 1)

fn bind_rec(f: Slots, sp: Span, at: Int, row: Int) -> Slots = bind_slot(f, sp, at, row)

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

fn slot_row(f: Slots, i: Int) -> Int {
   if i == 0 { f.r0 }
   else if i == 1 { f.r1 }
   else if i == 2 { f.r2 }
   else if i == 3 { f.r3 }
   else if i == 4 { f.r4 }
   else if i == 5 { f.r5 }
   else if i == 6 { f.r6 }
   else { f.r7 }
}

// ── the evaluation context ────────────────────────────────────────────────
// `tb` is the program's coherence table — the ONE registry every name
// resolves in, carried by value exactly as the frame is. `ty` is the type
// CODE of the declaration this expression initializes (1 — Int — for a fn
// body, whose declared return is Int). `in_fn` is whether a call is in the
// shape at all: a const initializer refuses one (err 1).

record Cx {
   tb: Table,
   ty: Int,
   in_fn: Bool,
   chain: Int,
   call: Int,
   pd: Int,
   fr: Slots,
}

fn top_cx(tb: Table, ty: Int, in_fn: Bool) -> Cx =
   Cx { tb: tb, ty: ty, in_fn: in_fn, chain: 0, call: 0, pd: 0, fr: empty_frame() }

// One nesting deeper — a paren or a call's argument list, the same number.
fn deeper(cx: Cx) -> Cx =
   Cx { tb: cx.tb, ty: cx.ty, in_fn: cx.in_fn, chain: cx.chain, call: cx.call, pd: cx.pd + 1, fr: cx.fr }

// A const initializer is a NEW expression under the REFERENCED const's own
// declared type: paren depth 0, no frame, no calls, one more link on the
// chain.
fn const_cx(cx: Cx, ty: Int) -> Cx =
   Cx { tb: cx.tb, ty: ty, in_fn: false, chain: cx.chain + 1, call: cx.call, pd: 0, fr: empty_frame() }

// A callee body is a NEW expression at one more call level, with exactly
// the param bindings and the declared Int return. The chain resets: a const
// chain cannot run through a fn, so its pigeonhole is per body.
fn callee_cx(cx: Cx, fr: Slots) -> Cx =
   Cx { tb: cx.tb, ty: 1, in_fn: true, chain: 0, call: cx.call + 1, pd: 0, fr: fr }

// The same expression under a DECLARED type: a binder's annotation names it
// and nothing else moves — the frame, the chain, the call depth and the
// nesting are the body's own, which is what tells this from `const_cx`.
fn ty_cx(cx: Cx, ty: Int) -> Cx =
   Cx { tb: cx.tb, ty: ty, in_fn: cx.in_fn, chain: cx.chain, call: cx.call, pd: cx.pd, fr: cx.fr }

fn with_bind(cx: Cx, sp: Span, v: Int) -> Cx =
   Cx { tb: cx.tb, ty: cx.ty, in_fn: cx.in_fn, chain: cx.chain, call: cx.call, pd: cx.pd, fr: bind(cx.fr, sp, v) }

fn with_bind_rec(cx: Cx, sp: Span, at: Int, row: Int) -> Cx =
   Cx { tb: cx.tb, ty: cx.ty, in_fn: cx.in_fn, chain: cx.chain, call: cx.call, pd: cx.pd, fr: bind_rec(cx.fr, sp, at, row) }

// ── checked arithmetic (CERT INT32-C forms) ───────────────────────────────
// Every op is pre-checked so the machine op can never wrap or trap. The
// check itself never overflows: each division's divisor is non-zero and no
// divisor is -1 with MIN as the dividend.
//
// An expression computes in the checked i64 word whatever the declaration's
// width: the width is met by the VALUE, at the declaration site (probe:
// `const X: u8 = (200 + 100) - 250;` is accepted with 50 — the intermediate
// 300 is a number of the fold word, not of the declared type).

// a + b leaves the word iff b > 0 and a > MAX - b, or b < 0 and a < MIN - b.
fn add_ovf(a: Int, b: Int) -> Bool {
   if b > 0 { a > Table::MAX_INT - b }
   else if b < 0 { a < Table::MIN_INT - b }
   else { false }
}

// a - b leaves the word iff b > 0 and a < MIN + b, or b < 0 and a > MAX + b.
fn sub_ovf(a: Int, b: Int) -> Bool {
   if b > 0 { a < Table::MIN_INT + b }
   else if b < 0 { a > Table::MAX_INT + b }
   else { false }
}

// a * b leaves the word, by quadrant. Division truncates toward zero, which
// is what each bound needs: the quotient is the largest cofactor that still
// fits.
fn mul_ovf(a: Int, b: Int) -> Bool {
   if a == 0 { false }
   else if b == 0 { false }
   else if a > 0 {
      if b > 0 { a > Table::MAX_INT / b } else { b < Table::MIN_INT / a }
   }
   else {
      if b > 0 { a < Table::MIN_INT / b } else { b < Table::MAX_INT / a }
   }
}

fn apply_add(op: Int, a: Int, b: Int, after: Int) -> EvalOut {
   if op == 43 {
      if add_ovf(a, b) { err_out(5) } else { ok_out(a + b, after) }
   }
   else {
      if sub_ovf(a, b) { err_out(5) } else { ok_out(a - b, after) }
   }
}

fn apply_mul(op: Int, a: Int, b: Int, after: Int) -> EvalOut {
   if op == 42 {
      if mul_ovf(a, b) { err_out(5) } else { ok_out(a * b, after) }
   }
   else if b == 0 { err_out(4) }
   else if (a == Table::MIN_INT) && (b == (0 - 1)) { err_out(5) }
   else if op == 47 { ok_out(a / b, after) }
   else { ok_out(a % b, after) }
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

// An operator PAIR is a Glyph token of span length 2; its two bytes name it.
// `&&` is (38,38), `||` is (124,124), `<=` (60,61), `>=` (62,61), `==`
// (61,61), `!=` (33,61) — the lexer's own longest match, never a byte this
// module re-scans for.
fn glyph2_is(src: Region, t: Token, b0: Int, b1: Int) -> Bool {
   if Lexer::kind_code(t.kind) != 7 { false }
   else if (t.span.end - t.span.start) != 2 { false }
   else {
      (Bytes::at(src, t.span.start)::Int == b0) && (Bytes::at(src, t.span.start + 1)::Int == b1)
   }
}

// ── the comparison operator ───────────────────────────────────────────────
// One code per spelling, 0 for "no comparison stands here". `<` and `>` are
// kinds of their own; the other four are Glyph pairs. A negative position is
// no comparison, so a refused walk reads as the absence it is.

fn no_cmp() -> CmpOp = CmpOp { code: 0, after: 0 }

fn cmp_op_at(src: Region, len: Int, pos: Int) -> CmpOp {
   if pos < 0 { no_cmp() }
   else {
      let t = Lexer::next_token(src, len, pos);
      let k = Lexer::kind_code(t.kind);
      if k == 48 { CmpOp { code: 1, after: t.span.end } }              // <
      else if k == 49 { CmpOp { code: 3, after: t.span.end } }         // >
      else if glyph2_is(src, t, 60, 61) { CmpOp { code: 2, after: t.span.end } }   // <=
      else if glyph2_is(src, t, 62, 61) { CmpOp { code: 4, after: t.span.end } }   // >=
      else if glyph2_is(src, t, 61, 61) { CmpOp { code: 5, after: t.span.end } }   // ==
      else if glyph2_is(src, t, 33, 61) { CmpOp { code: 6, after: t.span.end } }   // !=
      else { no_cmp() }
   }
}

// A truth is 0 or 1 in the fold word — the same two numbers `bit` carries,
// under its own class's name (Law 2).
fn truth_of(b: Bool) -> Int = if b { 1 } else { 0 }

// The six comparisons over two numbers of the fold word. Both operands are
// already exact, so no comparison can overflow or truncate.
fn compare(code: Int, a: Int, b: Int) -> Int {
   if code == 1 { truth_of(a < b) }
   else if code == 2 { truth_of(a <= b) }
   else if code == 3 { truth_of(a > b) }
   else if code == 4 { truth_of(a >= b) }
   else if code == 5 { truth_of(a == b) }
   else { truth_of(a != b) }
}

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
      if acc > (Table::MAX_INT - d) / 10 { Fold { err: 5, value: 0 } }
      else { fold_digits(src, s + 1, e, acc * 10 + d) }
   }
}

// Every 20-digit decimal exceeds the word, so the length is the first gate
// and the fold never sees a span it cannot pre-check. The word IS the law:
// nothing on the roster claims a range the checked i64 cannot spell — u64
// was STRUCK for exactly that claim — so err 5 here is the fold word's own
// boundary, never a type's half-truth.
fn eval_int_lit(src: Region, t: Token) -> EvalOut {
   if !digits_ok(src, t.span.start, t.span.end) { err_out(1) }
   else if (t.span.end - t.span.start) > 19 { err_out(5) }
   else {
      let f = fold_digits(src, t.span.start, t.span.end, 0);
      if f.err != 0 { err_out(f.err) } else { ok_out(f.value, t.span.end) }
   }
}

// ── the grammatical skip ──────────────────────────────────────────────────
// No name resolution, no values: the shape only. The skip accepts a
// syntactic SUPERSET of what eval accepts (the ascription atom anywhere, a
// trailing comma in an argument list, the TRUTH and TEXT atoms in any
// position, and the four input-idiom productions the header marks SKIP
// ONLY), and eval decides. Refusals: -1 the shape, -2 the nesting envelope,
// -3 (skip_body only) lets > 4, -4 (skip_body only) store statements > 4,
// -5 (skip_body only) a list bound outside `1..=Table::MAX_LIST_N`.
// A negative position in propagates as itself.

record Step { done: Bool, pos: Int }

fn skip_expr(src: Region, len: Int, pos: Int) -> Int = skip_expr_at(src, len, pos, 0)

// The skip cycle {skip_expr_at, skip_mul_at, skip_atom_at, skip_args_at,
// skip_arg, skip_if_at, skip_else_at, skip_cond_at, skip_cand_at,
// skip_cprim_at, skip_tatom_at, qcall_tail_at, skip_widen, skip_region_at,
// skip_lit_field, skip_list_at, skip_elem4, skip_elem, path_index_at}:
// one activation of each per nesting level, and the nesting guard makes 9
// levels exact (paren depth 0..8), so the cycle turns at most 8 times past
// its first — rec<8>. The `if` vertical ADDED six members and moved no
// factor; the INPUT vertical ADDED three and moved no factor either: a
// qualified call's parentheses ARE parentheses and a plex literal's braces
// ARE a nesting, so each passes the SAME guard before it deepens, and the
// 9-level bound is unchanged. The RECORDS vertical ADDED skip_lit_field and
// moved no factor: a literal's four field slots are SEQUENTIAL, written out
// exactly as an argument list's are, so they cost ONE frame per nesting
// level. The LIST vertical ADDED four and moved no factor for the same two
// reasons: a list literal's brackets and an index's brackets ARE a nesting,
// passing the SAME guard before they deepen, and the literal's sixteen
// element slots are SEQUENTIAL — four groups of four, written out — so they
// cost ONE frame per nesting level too. `skip_dots` is not a member — it
// reads tokens and calls nothing in the cycle. A comparison's two operands
// are sequential, not nested. Exactly one member declares it (E0901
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

// A qualified call's tail from just after its head NAME: `'::' NAME '('
// [expr (',' expr)*] ')'`, or `pos` itself when no `::` stands there (the
// head is a bare name). A `::` here COMMITS — no other production spells
// `NAME '::'` where an atom stands — and a shape that fails past it is the
// same err 1 the leftover position always earned from the caller's next
// expectation. A qualified call's parentheses ARE parentheses: the SAME
// guard, fired before the descent, and the same one number bounds it.
fn qcall_tail_at(src: Region, len: Int, pos: Int, pd: Int) -> Int {
   if pos < 0 { pos }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) != 50 { pos }
      else {
         let pn = Expect::kind(src, len, t.span.end, 1);
         let pl = Expect::kind(src, len, pn, 42);
         if pl < 0 { 0 - 1 }
         else if pd >= MAX_PD { 0 - 2 }
         else { skip_args_at(src, len, pl, pd + 1) }
      }
   }
}

// The ascription tail's word: `Int`, the fold word's own exit width, or
// `usize` — the Floor-facing alias of the same wide word, roster hole 10.
// Both are the skip's; only `Int` folds.
fn ty_tail_word(src: Region, len: Int, pos: Int) -> Int {
   let p = Expect::word(src, len, pos, "Int"::String);
   if p >= 0 { p } else { Expect::word(src, len, pos, "usize"::String) }
}

// `inner ')' '::' tyword` after an open paren — the ascription atom's tail,
// or -1 when the shape is an ordinary grouping. The inner is a NAME or a
// qualified call, told apart by its `::` alone.
fn skip_widen(src: Region, len: Int, pos: Int, pd: Int) -> Int {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) != 1 { 0 - 1 }
   else {
      let pi = qcall_tail_at(src, len, t.span.end, pd);
      let p1 = Expect::kind(src, len, pi, 43);
      let p2 = Expect::kind(src, len, p1, 50);
      ty_tail_word(src, len, p2)
   }
}

// `'{' NAME ':'` — the three-token lookahead that tells a plex literal from
// a bare name. A name followed by `{` also stands where a condition stands
// (`if flag { … }`), so the literal is told apart by its OWN shape, exactly
// as the ascription atom is told from a grouping: no expression of this
// grammar spells a `:` inside a brace, so the lookahead is exact.
fn region_head_at(src: Region, len: Int, pos: Int) -> Bool {
   let pb = Expect::kind(src, len, pos, 40);
   let pn = Expect::kind(src, len, pb, 1);
   Expect::kind(src, len, pn, 51) >= 0
}

// One field slot of a plex literal: the closing brace (done), or
// `NAME ':' atom` and a comma (continue), or that and the closing brace
// (done). The shape mirrors `skip_arg` exactly, and for the same reason.
fn skip_lit_field(src: Region, len: Int, pos: Int, pd: Int) -> Step {
   if pos < 0 { Step { done: true, pos: pos } }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) == 41 { Step { done: true, pos: t.span.end } }
      else {
         let pn = Expect::kind(src, len, pos, 1);
         let pc = Expect::kind(src, len, pn, 51);
         let pa = skip_atom_at(src, len, pc, pd);
         if pa < 0 { Step { done: true, pos: pa } }
         else {
            let tn = Lexer::next_token(src, len, pa);
            let kn = Lexer::kind_code(tn.kind);
            if kn == 53 { Step { done: false, pos: tn.span.end } }
            else if kn == 41 { Step { done: true, pos: tn.span.end } }
            else { Step { done: true, pos: 0 - 1 } }
         }
      }
   }
}

// `'{' NAME ':' atom (',' NAME ':' atom)* '}'` from just after the head
// NAME. The braces ARE a nesting — the same guard, fired before the descent
// — so every field atom stands one level deeper. At most `Table::MAX_FIELDS`
// slots are the shape; a fifth is not (-1). The four slots are written out,
// so a literal costs ONE frame per nesting level, exactly as an argument
// list does. WHICH field words a plex declares is the value world's
// business: the skip takes any four, which is the superset it is declared
// to be, and eval — which reads the record's row — decides.
fn skip_region_at(src: Region, len: Int, pos: Int, pd: Int) -> Int {
   if pd >= MAX_PD { 0 - 2 }
   else {
      let pb = Expect::kind(src, len, pos, 40);
      let s0 = skip_lit_field(src, len, pb, pd + 1);
      if s0.done { s0.pos }
      else {
         let s1 = skip_lit_field(src, len, s0.pos, pd + 1);
         if s1.done { s1.pos }
         else {
            let s2 = skip_lit_field(src, len, s1.pos, pd + 1);
            if s2.done { s2.pos }
            else {
               let s3 = skip_lit_field(src, len, s2.pos, pd + 1);
               if s3.done { s3.pos } else { 0 - 1 }
            }
         }
      }
   }
}

// `('.' NAME)+` from just after the head NAME — the field-access path. Its
// own cycle, entered by the skip and by nothing else: it reads tokens and
// calls no member of the skip cycle, so it costs one frame beside it and
// moves no factor. rec<4>: a path descends into a record-typed field, and
// nesting is acyclic and declaration-ordered — each link names a record
// registered strictly earlier — so `Table::MAX_RECORDS` links is the whole
// envelope by pigeonhole, and a fifth is not the shape.
fn rec<4> skip_dots(src: Region, len: Int, pos: Int, n: Int) -> Int {
   if pos < 0 { pos }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) != 54 { pos }
      else if n >= Table::MAX_RECORDS { 0 - 1 }
      else {
         let pn = Expect::kind(src, len, t.span.end, 1);
         if pn < 0 { 0 - 1 } else { skip_dots(src, len, pn, n + 1) }
      }
   }
}

// `true`, `false` and a char literal are one token each: the skip takes
// them wherever an atom stands, which is the superset it is declared to be.
// A const declaration of ANY class is one `skip_expr` to Recognize, and
// eval — which knows the declared class — is what refuses `1 + 'x'`.
fn is_leaf_kind(k: Int) -> Bool = ((k == 2) || (k == 5)) || ((k == 140) || (k == 141))

fn skip_atom_at(src: Region, len: Int, pos: Int, pd: Int) -> Int {
   if pos < 0 { pos }
   else {
      let t = Lexer::next_token(src, len, pos);
      let k = Lexer::kind_code(t.kind);
      if is_leaf_kind(k) { t.span.end }
      else if k == 1 {
         let t2 = Lexer::next_token(src, len, t.span.end);
         let k2 = Lexer::kind_code(t2.kind);
         if k2 == 50 { qcall_tail_at(src, len, t.span.end, pd) }
         else if (k2 == 40) && region_head_at(src, len, t.span.end) {
            skip_region_at(src, len, t.span.end, pd)
         }
         else if k2 == 54 { skip_dots(src, len, t.span.end, 0) }
         else if k2 == 44 { skip_dots(src, len, path_index_at(src, len, t.span.end, pd), 0) }
         else if k2 != 42 { t.span.end }
         else if pd >= MAX_PD { 0 - 2 }
         else { skip_args_at(src, len, t2.span.end, pd + 1) }
      }
      else if k == 44 { skip_list_at(src, len, t.span.end, pd) }
      else if k == 42 {
         let w = skip_widen(src, len, t.span.end, pd);
         if w >= 0 { w }
         else if pd >= MAX_PD { 0 - 2 }
         else {
            let e = skip_expr_at(src, len, t.span.end, pd + 1);
            Expect::kind(src, len, e, 43)
         }
      }
      else if k == 136 {
         if pd >= MAX_PD { 0 - 2 } else { skip_if_at(src, len, t.span.end, pd + 1) }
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

// One element slot of a list literal: the closing bracket (done), or one
// expr and a comma (continue), or one expr and the closing bracket (done).
// The shape mirrors `skip_arg` exactly, and for the same reason.
fn skip_elem(src: Region, len: Int, pos: Int, pd: Int) -> Step {
   if pos < 0 { Step { done: true, pos: pos } }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) == 45 { Step { done: true, pos: t.span.end } }
      else {
         let e = skip_expr_at(src, len, pos, pd);
         if e < 0 { Step { done: true, pos: e } }
         else {
            let tn = Lexer::next_token(src, len, e);
            let kn = Lexer::kind_code(tn.kind);
            if kn == 53 { Step { done: false, pos: tn.span.end } }
            else if kn == 45 { Step { done: true, pos: tn.span.end } }
            else { Step { done: true, pos: 0 - 1 } }
         }
      }
   }
}

// Four element slots, written out — the group `skip_args_at` is, one axis
// over. A done Step passes through untouched, so the groups compose without
// a second law.
fn skip_elem4(src: Region, len: Int, s: Step, pd: Int) -> Step {
   if s.done { s }
   else {
      let a = skip_elem(src, len, s.pos, pd);
      if a.done { a }
      else {
         let b = skip_elem(src, len, a.pos, pd);
         if b.done { b }
         else {
            let c = skip_elem(src, len, b.pos, pd);
            if c.done { c } else { skip_elem(src, len, c.pos, pd) }
         }
      }
   }
}

// `'[' expr (',' expr)* ']'` from just after the `[`. At most
// `Table::MAX_LIST_N` elements are the shape — no list type declares a wider
// bound, so a seventeenth element fits no reservation this compiler computes
// — and they are laid four groups of four, the same 4 × 4 = 16 the literal
// fold counts. The slots are written out, so a list literal costs ONE frame
// per nesting level exactly as an argument list does. WHICH elements a list
// admits is the value world's business: the skip takes any sixteen, which is
// the superset it is declared to be, and eval — which reads the row —
// decides.
fn skip_list_at(src: Region, len: Int, pos: Int, pd: Int) -> Int {
   if pd >= MAX_PD { 0 - 2 }
   else {
      let g0 = skip_elem4(src, len, Step { done: false, pos: pos }, pd + 1);
      let g1 = skip_elem4(src, len, g0, pd + 1);
      let g2 = skip_elem4(src, len, g1, pd + 1);
      let g3 = skip_elem4(src, len, g2, pd + 1);
      if g3.done { g3.pos } else { 0 - 1 }
   }
}

// `cond '{' expr '}' 'else' arm` from just after the `if` keyword. The
// caller guarded and deepened, so the condition and both branches walk at
// THIS level and each `else if` arm takes one more.
fn skip_if_at(src: Region, len: Int, pos: Int, pd: Int) -> Int {
   let c = skip_cond_at(src, len, pos, pd);
   let pb = Expect::kind(src, len, c, 40);
   let px = skip_expr_at(src, len, pb, pd);
   let pc = Expect::kind(src, len, px, 41);
   let pe = Expect::kind(src, len, pc, 137);
   skip_else_at(src, len, pe, pd)
}

// The `else` tail: another arm — one nesting deeper, guarded first — or the
// final branch. `pos` is just after the `else` keyword.
fn skip_else_at(src: Region, len: Int, pos: Int, pd: Int) -> Int {
   if pos < 0 { pos }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) != 136 {
         let pb = Expect::kind(src, len, pos, 40);
         let px = skip_expr_at(src, len, pb, pd);
         Expect::kind(src, len, px, 41)
      }
      else if pd >= MAX_PD { 0 - 2 }
      else { skip_if_at(src, len, t.span.end, pd + 1) }
   }
}

// The condition tiers, ONE operator per level exactly as the number tiers:
// a second `||` or `&&` is not this grammar's and the walk simply stops,
// leaving the position for the caller's next expectation to refuse.
fn skip_cond_at(src: Region, len: Int, pos: Int, pd: Int) -> Int {
   if pos < 0 { pos }
   else {
      let l = skip_cand_at(src, len, pos, pd);
      if l < 0 { l }
      else {
         let t = Lexer::next_token(src, len, l);
         if glyph2_is(src, t, 124, 124) { skip_cand_at(src, len, t.span.end, pd) } else { l }
      }
   }
}

fn skip_cand_at(src: Region, len: Int, pos: Int, pd: Int) -> Int {
   if pos < 0 { pos }
   else {
      let l = skip_cprim_at(src, len, pos, pd);
      if l < 0 { l }
      else {
         let t = Lexer::next_token(src, len, l);
         if glyph2_is(src, t, 38, 38) { skip_cprim_at(src, len, t.span.end, pd) } else { l }
      }
   }
}

// One truth primary. The SUPERSET the skip is declared to be shows here
// twice: a primary that walks as a number expression with no comparator
// after it lands where that expression ended — `1` walks as readily as
// `true` — and eval, which knows the classes, is what refuses it. A leading
// `(` that no number expression can walk is the truth grouping.
fn skip_cprim_at(src: Region, len: Int, pos: Int, pd: Int) -> Int {
   if pos < 0 { pos }
   else {
      let t = Lexer::next_token(src, len, pos);
      if op_char(src, t) == 33 { skip_tatom_at(src, len, t.span.end, pd) }
      else {
         let e = skip_expr_at(src, len, pos, pd);
         if e >= 0 {
            let c = cmp_op_at(src, len, e);
            if c.code == 0 { e } else { skip_expr_at(src, len, c.after, pd) }
         }
         else if Lexer::kind_code(t.kind) != 42 { e }
         else if pd >= MAX_PD { 0 - 2 }
         else {
            let inner = skip_cond_at(src, len, t.span.end, pd + 1);
            Expect::kind(src, len, inner, 43)
         }
      }
   }
}

// `true`, `false` and a NAME are one token each; a `(` opens a condition,
// one nesting deeper.
fn skip_tatom_at(src: Region, len: Int, pos: Int, pd: Int) -> Int {
   if pos < 0 { pos }
   else {
      let t = Lexer::next_token(src, len, pos);
      let k = Lexer::kind_code(t.kind);
      if ((k == 140) || (k == 141)) || (k == 1) { t.span.end }
      else if k != 42 { 0 - 1 }
      else if pd >= MAX_PD { 0 - 2 }
      else {
         let inner = skip_cond_at(src, len, t.span.end, pd + 1);
         Expect::kind(src, len, inner, 43)
      }
   }
}

// The dead-side walks, each from depth 0 — a skipped arm and a skipped
// short-circuit operand measure their OWN envelope, exactly as an uncalled
// fn body does. The eval cycle enters them here and so does the emitter,
// through the ONE spelling (Law 2).
fn skip_else(src: Region, len: Int, pos: Int) -> Int = skip_else_at(src, len, pos, 0)

fn skip_cand(src: Region, len: Int, pos: Int) -> Int = skip_cand_at(src, len, pos, 0)

fn skip_cprim(src: Region, len: Int, pos: Int) -> Int = skip_cprim_at(src, len, pos, 0)

fn skip_body(src: Region, len: Int, pos: Int) -> Int = skip_lets(src, len, pos, 0)

// let* then the tail. Four lets are the shape, a fifth is -3. Five
// activations at most — rec<4>: the release statement is ONE optional step
// BETWEEN the lets and the tail expression, no member of this cycle, so the
// let count still bounds every turn and the number is unchanged.
fn rec<4> skip_lets(src: Region, len: Int, pos: Int, nl: Int) -> Int {
   if pos < 0 { pos }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) != 128 { skip_tail(src, len, pos) }
      else if nl >= MAX_LETS { 0 - 3 }
      else {
         let la = let_at(src, len, t.span.end);
         if la.after < 0 { la.after } else { skip_lets(src, len, la.after, nl + 1) }
      }
   }
}

// A binder's declared TYPE: one Ident — the scalar and record roster, whose
// law is the fold's and registration's — or a list type spelling, the ONE
// walk `list_ty_at` states. A bound outside the envelope leaves the skip as
// -5, carried exactly as the let and store envelopes carry -3 and -4, and
// named err 20 where those are named err 14 and err 18: the skip carries the
// number, and the pass above it names the law (Law 2).
fn skip_ty_at(src: Region, len: Int, pos: Int) -> Int {
   if pos < 0 { pos }
   else if !is_list_ty(src, len, pos) { Expect::kind(src, len, pos, 1) }
   else {
      let lt = list_ty_at(src, len, pos);
      if lt.err == 20 { 0 - 5 } else if lt.err != 0 { 0 - 1 } else { lt.after }
   }
}

// The binder between `let` and `=`, ONE walk: a NAME with its declared type
// optionally annotated, or the MUTABLE binder `mut NAME ':' TYPE` — the
// bootstrap's own spelling, one spelling and no second (Law 2). A MUTABLE
// local's type is MANIFEST because it is memory the compiler must size
// before the first instruction (Law 1), and a size is read off a declared
// type's row, never inferred from a value; an immutable binding may wear the
// same annotation, and ONE type walk reads both — a list type is a size
// before it is anything else, so its binder is annotated whichever way it
// binds.
//
// `ty` is WHERE the declared type stands — a position, never a copy — and -1
// when the binder wears none; `after` is the position past the binder. The
// grammatical skip reads `after`, registration reads `ty`, and the emitter
// reads both, so one walk serves all three: `parse_fields`'s own law, one
// axis over. `Binder` stands in Eval.ckh with the walk that answers it.

fn binder_at(src: Region, len: Int, pos: Int) -> Binder {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) == 129 {
      let pc = Expect::kind(src, len, Expect::kind(src, len, t.span.end, 1), 51);
      Binder { ty: pc, after: skip_ty_at(src, len, pc) }
   }
   else {
      let pn = Expect::kind(src, len, pos, 1);
      if pn < 0 { Binder { ty: 0 - 1, after: pn } }
      else if Lexer::kind_code(Lexer::next_token(src, len, pn).kind) != 51 {
         Binder { ty: 0 - 1, after: pn }
      }
      else {
         let pc = Expect::kind(src, len, pn, 51);
         Binder { ty: pc, after: skip_ty_at(src, len, pc) }
      }
   }
}

// One `let` statement read IN PLACE from just after the keyword:
// `BINDER '=' expr ';'`. `after` is the position past the `;`, carrying every
// refusal the parts carry; `ty` is the binder's own, passed straight through.
// The grammatical skip walks the shape and registration reads the
// annotation — ONE walk, two readers, so no second grammar of a binding can
// drift from it (Law 2).
record LetAt { ty: Int, after: Int }

fn let_at(src: Region, len: Int, pos: Int) -> LetAt {
   let b = binder_at(src, len, pos);
   let pe = Expect::kind(src, len, b.after, 59);
   LetAt { ty: b.ty, after: Expect::kind(src, len, skip_expr(src, len, pe), 52) }
}

// The body's tail: the store statements, then at most ONE qualified-call
// statement — the release the carve idiom spells last — and then the tail
// expression. The release is at most once, and only HERE: a SECOND one
// leaves its `;` where the tail expression ended, and a statement BEFORE the
// lets leaves the `let` keyword where an atom was expected. Both are the
// shape refusal the walk already carried.
fn skip_tail(src: Region, len: Int, pos: Int) -> Int =
   skip_expr(src, len, skip_stmt(src, len, skip_stores(src, len, pos, 0)))

// `PATH 'with' 'mut' expr ';'`, zero or more. Four are the shape, a fifth is
// -4 — the store envelope, this walk's own pigeonhole and no member of the
// let envelope: a store is a statement, not a binding. rec<4>.
fn rec<4> skip_stores(src: Region, len: Int, pos: Int, ns: Int) -> Int {
   if pos < 0 { pos }
   else {
      let ph = store_path_at(src, len, pos);
      if ph < 0 { pos }
      else if ns >= MAX_STORES { 0 - 4 }
      else {
         let pm = Expect::kind(src, len, Expect::kind(src, len, ph, 142), 129);
         let ps = Expect::kind(src, len, skip_expr(src, len, pm), 52);
         if ps < 0 { ps } else { skip_stores(src, len, ps, ns + 1) }
      }
   }
}

// The ONE optional index projection of a path: `'[' expr ']'`, or `pos`
// itself when none stands there. A list value's projection is its index and
// a record value's is its field word, and one path composes both — one
// operator, two projections, no second spelling (Law 2). The brackets ARE a
// nesting — the same guard, fired before the descent — so an atom's index
// deepens where a statement target's, entered at depth 0, is its OWN
// expression, the law `skip_stmt` already keeps.
fn path_index_at(src: Region, len: Int, pos: Int, pd: Int) -> Int {
   if pos < 0 { pos }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) != 44 { pos }
      else if pd >= MAX_PD { 0 - 2 }
      else { Expect::kind(src, len, skip_expr_at(src, len, t.span.end, pd + 1), 45) }
   }
}

// `NAME ('[' expr ']')? ('.' NAME)*` standing before `with` — the store
// statement's target, told from a tail expression by the keyword that
// follows it and by nothing else, so no lookahead of this walk can mistake
// `w.a` the value for `w.a` the target. At least ONE projection is the law: a
// bare name names no place, whichever projection reaches it. -1 when no such
// path stands at `pos`.
fn store_path_at(src: Region, len: Int, pos: Int) -> Int {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) != 1 { 0 - 1 }
   else {
      let pd = skip_dots(src, len, path_index_at(src, len, t.span.end, 0), 0);
      if pd < 0 { 0 - 1 }
      else if pd == t.span.end { 0 - 1 }
      else if Lexer::kind_code(Lexer::next_token(src, len, pd).kind) != 142 { 0 - 1 }
      else { pd }
   }
}

// `NAME '::' NAME '(' args ')' ';'`, or `pos` itself when no such statement
// stands there. A statement is its OWN expression, so it starts at paren
// depth 0 — the law a fn body and a const initializer already keep.
fn skip_stmt(src: Region, len: Int, pos: Int) -> Int {
   if pos < 0 { pos }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) != 1 { pos }
      else {
         let t2 = Lexer::next_token(src, len, t.span.end);
         if Lexer::kind_code(t2.kind) != 50 { pos }
         else { Expect::kind(src, len, qcall_tail_at(src, len, t.span.end, 0), 52) }
      }
   }
}

// ── the list type spelling: ONE walk ──────────────────────────────────────
// `'List' '<' NAME ',' INTLIT '>'` — the ONE walk that spells a list type.
// The grammatical skip enters it at a binder's annotation and registration,
// the fold's binder and the emitter's read the SAME walk, so no second
// grammar can drift from it (Law 2): `parse_fields`'s own law, one axis over.
//
// The TYPE law is deliberately NOT in this walk, for `parse_fields`'s reason
// exactly — the skip has no table and registration does, so one grammar
// serves both and the law reads the element span afterwards.
//
// The bound is a MAXIMUM and never a length (docs/values.md): it fixes the
// RESERVATION, and `Table::list_res` is the number that follows from it. A
// bound outside `1..=Table::MAX_LIST_N` is err 20 — a reservation of no
// elements has no width, and one past the envelope has no row to stand in
// (Law 1). A bound past the fold word is outside that range too, which is
// why its decimal's own refusal lands on the same law and not on the shape.

// Whether the declared type standing at `pos` is a LIST type spelling: its
// head word and nothing more, the one lookahead that tells the two type
// rosters apart. The grammatical skip and registration ask it alike, so
// neither can decide it a second way (Law 2).
fn is_list_ty(src: Region, len: Int, pos: Int) -> Bool =
   Token::word_is(src, Lexer::next_token(src, len, pos), "List"::String)

fn bad_list_ty(e: Int) -> ListTy = ListTy { err: e, elem: nil_span(), n: 0, after: 0 - 1 }

fn list_ty_at(src: Region, len: Int, pos: Int) -> ListTy {
   let pl = Expect::kind(src, len, Expect::word(src, len, pos, "List"::String), 48);
   if pl < 0 { bad_list_ty(1) }
   else {
      let el = Lexer::next_token(src, len, pl);
      if Lexer::kind_code(el.kind) != 1 { bad_list_ty(1) }
      else {
         let pc = Expect::kind(src, len, el.span.end, 53);
         if pc < 0 { bad_list_ty(1) }
         else {
            let nt = Lexer::next_token(src, len, pc);
            if Lexer::kind_code(nt.kind) != 2 { bad_list_ty(1) }
            else {
               let pg = Expect::kind(src, len, nt.span.end, 49);
               if pg < 0 { bad_list_ty(1) }
               else {
                  let nv = eval_int_lit(src, nt);
                  if (nv.err != 0) || ((nv.value < 1) || (nv.value > Table::MAX_LIST_N)) { bad_list_ty(20) }
                  else { ListTy { err: 0, elem: el.span, n: nv.value, after: pg } }
               }
            }
         }
      }
   }
}

// The ELEMENT type law — `field_ty_ok`'s, one axis over: `Int` is the leaf,
// and every other spelling must be a record row the table ALREADY holds, the
// order rule that makes nesting acyclic (Law 1). `list_erow` answers exactly
// the number a kind-5 row carries (`Table::list_row`'s `erow`): -1 for the
// leaf, and -1 for a name no record row spells, which is why `list_ty_ok` is
// what tells those two apart — `field_rec` beside `field_ty_ok`, verbatim.
fn list_is_int(src: Region, lt: ListTy) -> Bool = Token::span_is(src, lt.elem, "Int"::String)

fn list_erow(src: Region, tb: Table, lt: ListTy) -> Int {
   let k = Table::index_of(src, tb, lt.elem);
   if k < 0 { 0 - 1 } else if Table::row_of(tb, k).kind != 4 { 0 - 1 } else { k }
}

fn list_ty_ok(src: Region, tb: Table, lt: ListTy) -> Bool =
   (lt.err == 0) && (list_is_int(src, lt) || (list_erow(src, tb, lt) >= 0))

// ── the registration pass: ONE walk, ONE registry ─────────────────────────

// The ascription word at `pos`: its type code and the position after it.
// A word off the roster is -1 in BOTH fields, so the walk that reads it
// refuses through its ordinary negative-position path. Recognize's pass 1
// refuses such a declaration before any eval runs, so this is a defensive
// refusal, never a crash and never a second diagnostic. `TyWord` stands in
// Eval.ckh with the walk that answers it.

fn bad_ty_word() -> TyWord = TyWord { code: 0 - 1, after: 0 - 1 }

fn ty_word_at(src: Region, len: Int, pos: Int) -> TyWord {
   if pos < 0 { bad_ty_word() }
   else {
      let t = Lexer::next_token(src, len, pos);
      let c = Table::scalar_code(src, t);
      if c < 0 { bad_ty_word() } else { TyWord { code: c, after: t.span.end } }
   }
}

fn bad_reg() -> Reg = Reg { err: 1, tb: Table::empty_table() }

// Register the const declarations from the section start, in source order.
// Recognize refuses a program with more than 8 consts before this pass runs,
// so walking 8 and moving on is exact, not a truncation: a 9th decl cannot
// exist in an accepted program.
fn rec<8> reg_consts(src: Region, len: Int, pos: Int, tb: Table, k: Int) -> Reg {
   if k >= Table::MAX_CONSTS { reg_fns(src, len, pos, tb, 0) }
   else {
      let kw = Expect::kind(src, len, pos, 111);
      if kw < 0 { reg_fns(src, len, pos, tb, 0) }
      else {
         let nt = Lexer::next_token(src, len, kw);
         if Lexer::kind_code(nt.kind) != 1 { bad_reg() }
         else {
            let pc = Expect::kind(src, len, nt.span.end, 51);
            let tw = ty_word_at(src, len, pc);
            let pe = Expect::kind(src, len, tw.after, 59);
            if pe < 0 { bad_reg() }
            else {
               let px = skip_expr(src, len, pe);
               let ps = Expect::kind(src, len, px, 52);
               if ps < 0 { bad_reg() }
               else {
                  let r = Table::insert(src, tb, Table::const_row(nt.span, tw.code, pe));
                  if r.err != 0 { r } else { reg_consts(src, len, ps, r.tb, k + 1) }
               }
            }
         }
      }
   }
}

fn bad_params() -> Params =
   Params {
      bad: true, n: 0,
      p0: nil_span(), p1: nil_span(), p2: nil_span(), p3: nil_span(),
      t0: 0 - 1, t1: 0 - 1, t2: 0 - 1, t3: 0 - 1,
      after: 0 - 1,
   }

fn empty_params() -> Params =
   Params {
      bad: false, n: 0,
      p0: nil_span(), p1: nil_span(), p2: nil_span(), p3: nil_span(),
      t0: 0 - 1, t1: 0 - 1, t2: 0 - 1, t3: 0 - 1,
      after: 0,
   }

fn add_param(ps: Params, sp: Span, ty: Int) -> Params =
   Params {
      bad: false,
      n: ps.n + 1,
      p0: pick_span(ps.n, 0, sp, ps.p0),
      p1: pick_span(ps.n, 1, sp, ps.p1),
      p2: pick_span(ps.n, 2, sp, ps.p2),
      p3: pick_span(ps.n, 3, sp, ps.p3),
      t0: pick(ps.n, 0, ty, ps.t0),
      t1: pick(ps.n, 1, ty, ps.t1),
      t2: pick(ps.n, 2, ty, ps.t2),
      t3: pick(ps.n, 3, ty, ps.t3),
      after: ps.after,
   }

fn close_params(ps: Params, after: Int) -> Params =
   Params {
      bad: false, n: ps.n,
      p0: ps.p0, p1: ps.p1, p2: ps.p2, p3: ps.p3,
      t0: ps.t0, t1: ps.t1, t2: ps.t2, t3: ps.t3,
      after: after,
   }

fn param_span(ps: Params, i: Int) -> Span {
   if i == 0 { ps.p0 }
   else if i == 1 { ps.p1 }
   else if i == 2 { ps.p2 }
   else { ps.p3 }
}

// WHERE slot `i`'s declared type stands — a position, never a copy
// (`binder_at`'s own idiom), so every reader enters the one type walk there.
fn param_ty(ps: Params, i: Int) -> Int {
   if i == 0 { ps.t0 }
   else if i == 1 { ps.t1 }
   else if i == 2 { ps.t2 }
   else { ps.t3 }
}

fn parse_params(src: Region, len: Int, pos: Int) -> Params =
   params_from(src, len, pos, empty_params())

// The position past a parameter's declared type: `Int`, or a list type
// spelling read by THE one walk (`list_ty_at`) — one roster, no second
// grammar (Law 2). A refusal of either — the bound law included — is the
// Params walk's one negative: pass 1 (`Recognize::walk_params`) reads the
// same two walks and names err 20 before any caller of this one runs.
fn param_ty_after(src: Region, len: Int, pos: Int) -> Int {
   if pos < 0 { pos }
   else if !is_list_ty(src, len, pos) { Expect::word(src, len, pos, "Int"::String) }
   else {
      let lt = list_ty_at(src, len, pos);
      if lt.err != 0 { 0 - 1 } else { lt.after }
   }
}

// `[NAME ':' TYPE (',' NAME ':' TYPE)*] ')'` from just after the open
// paren, TYPE being `Int` or a list type spelling — the signature's whole
// roster, `param_ty_after`'s one dispatch. Four params are the shape
// (Recognize refuses a fifth at the decl), so five activations at most —
// rec<4>. Each slot carries its name span and WHERE its declared type
// stands.
fn rec<4> params_from(src: Region, len: Int, pos: Int, ac: Params) -> Params {
   if pos < 0 { bad_params() }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) == 43 { close_params(ac, t.span.end) }
      else if ac.n >= MAX_PARAMS { bad_params() }
      else if Lexer::kind_code(t.kind) != 1 { bad_params() }
      else {
         let pc = Expect::kind(src, len, t.span.end, 51);
         let pt = param_ty_after(src, len, pc);
         if pt < 0 { bad_params() }
         else {
            let ac2 = add_param(ac, t.span, pc);
            let tn = Lexer::next_token(src, len, pt);
            let kn = Lexer::kind_code(tn.kind);
            if kn == 53 { params_from(src, len, tn.span.end, ac2) }
            else if kn == 43 { close_params(ac2, tn.span.end) }
            else { bad_params() }
         }
      }
   }
}

fn no_fref() -> FnRef = FnRef { found: false, bad: false, ps: empty_params(), body: 0 }

fn bad_fref() -> FnRef = FnRef { found: false, bad: true, ps: empty_params(), body: 0 }

// Register the fn declarations past the const section, in source order.
// Recognize refuses more than 8 fns, so 8 registered decls is exact — the
// same pigeonhole the call envelope rests on.
fn rec<8> reg_fns(src: Region, len: Int, pos: Int, tb: Table, k: Int) -> Reg {
   if k >= Table::MAX_FNS { Reg { err: 0, tb: tb } }
   else if pos < 0 { bad_reg() }
   else {
      let kw = Expect::kind(src, len, pos, 104);
      if kw < 0 { Reg { err: 0, tb: tb } }
      else {
         let nt = Lexer::next_token(src, len, kw);
         if Lexer::kind_code(nt.kind) != 1 { bad_reg() }
         else {
            let pb = fn_body_of(src, len, nt.span);
            if pb < 0 { bad_reg() }
            else {
               let pe = skip_body(src, len, pb);
               let pr = Expect::kind(src, len, pe, 41);
               if pr < 0 { bad_reg() }
               else {
                  let r = Table::insert(src, tb, Table::fn_row(nt.span, pb));
                  if r.err != 0 { r } else { reg_fns(src, len, pr, r.tb, k + 1) }
               }
            }
         }
      }
   }
}

// Register the record declarations at the head of the section, in source
// order. The ORDER is the law, not the layout: a field's type must already
// be a row when its declaration is read, so nesting is acyclic structurally
// and every record's Σ-size is a number this pass computes exactly once
// (Law 1). Recognize refuses a fifth record (err 16) before this pass runs.
fn rec<4> reg_records(src: Region, len: Int, pos: Int, tb: Table, k: Int) -> Reg {
   if k >= Table::MAX_RECORDS { reg_consts(src, len, pos, tb, 0) }
   else {
      let kw = Expect::kind(src, len, pos, 106);
      if kw < 0 { reg_consts(src, len, pos, tb, 0) }
      else {
         let nt = Lexer::next_token(src, len, kw);
         if Lexer::kind_code(nt.kind) != 1 { bad_reg() }
         else {
            let pb = Expect::kind(src, len, nt.span.end, 40);
            if pb < 0 { bad_reg() }
            else {
               let fs = parse_fields(src, len, pb);
               if fs.err != 0 { Reg { err: fs.err, tb: Table::empty_table() } }
               else if fields_dup(src, fs) { Reg { err: 9, tb: Table::empty_table() } }
               else if !fields_ty_ok(src, tb, fs) { bad_reg() }
               else {
                  let r = Table::insert(src, tb,
                     Table::record_row(nt.span, fields_size(src, tb, fs), pb));
                  if r.err != 0 { r } else { reg_records(src, len, fs.after, r.tb, k + 1) }
               }
            }
         }
      }
   }
}

// ── registration: the instantiations become rows ──────────────────────────
// A `List<T, N>` has no declaration of its own — the one it reads is
// stdlib/Types.ck's — so what registers it is its USE: every let binder that
// ANNOTATES a list type is one instantiation, every list-spelled PARAMETER
// is one too, and ONE row per distinct `(erow, n)` is the monomorphisation
// law `Table::list_insert` states. What forces registration at all is that
// a frame binding carries a ROW INDEX, and a row computed where it is asked
// has no index to carry — an argument crosses the fn boundary as its row
// for that same reason.
//
// This pass runs over the ROWS, and so it runs LAST. Every fn row already
// carries WHERE its signature and body stand, so the fn header's grammar is
// read exactly once (Law 2) — `Recognize::fold_consts` reads a const's
// initializer off its own row for that same reason — and running last IS
// the order rule: every record row exists before any signature or body is
// read, so an element's row is a row this table already holds and nesting
// stays acyclic. An element name no RECORD row spells is err 1,
// `field_ty_ok`'s verdict one axis over.
//
// A fifth DISTINCT instantiation is err 19 — `Table::MAX_LISTS` is a row cap,
// the record and const caps' twin. The count is `tb.n - nd`, `nd` being the
// declaration rows: this pass is the only producer of a kind-5 row, so every
// row it appends past `nd` is one instantiation and nothing counts them a
// second time. `nd` is at most twenty and `MAX_LISTS` is four, so the
// twenty-fourth row is the last one either law admits — exact both
// directions (Law 4), which is why `list_insert`'s own `MAX_ROWS` refusal
// stays what it is: defensive, never reached.

fn reg_binder_ty(src: Region, len: Int, tb: Table, nd: Int, ty: Int) -> Reg {
   if ty < 0 { Reg { err: 0, tb: tb } }
   else if !is_list_ty(src, len, ty) { Reg { err: 0, tb: tb } }
   else {
      let lt = list_ty_at(src, len, ty);
      if lt.err != 0 { Reg { err: lt.err, tb: Table::empty_table() } }
      else if !list_ty_ok(src, tb, lt) { bad_reg() }
      else {
         let er = list_erow(src, tb, lt);
         if (Table::list_index(tb, er, lt.n) < 0) && ((tb.n - nd) >= Table::MAX_LISTS) {
            Reg { err: 19, tb: Table::empty_table() }
         }
         else { Table::list_insert(tb, er, lt.n) }
      }
   }
}

// One body's let binders, from just after its `{`. Four lets are the shape
// and a fifth is refused by pass 1 before this pass runs, so stopping at
// MAX_LETS is exact, never a truncation — `reg_consts`'s own pigeonhole.
// rec<4>: the let envelope, the guard firing before the recursion.
fn rec<4> reg_lets(src: Region, len: Int, pos: Int, tb: Table, nd: Int, nl: Int) -> Reg {
   if pos < 0 { bad_reg() }
   else if nl >= MAX_LETS { Reg { err: 0, tb: tb } }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) != 128 { Reg { err: 0, tb: tb } }
      else {
         let la = let_at(src, len, t.span.end);
         if la.after < 0 { bad_reg() }
         else {
            let r = reg_binder_ty(src, len, tb, nd, la.ty);
            if r.err != 0 { r } else { reg_lets(src, len, la.after, r.tb, nd, nl + 1) }
         }
      }
   }
}

// One fn's parameter list: each list-spelled declared type is a USE exactly
// as an annotated binder's is, read through the same `reg_binder_ty` at the
// position the one params walk carried. Written out over the four slots —
// a parameter list is no recursion, `build_frame`'s own shape.
fn reg_params(src: Region, len: Int, tb: Table, nd: Int, ps: Params) -> Reg {
   let r0 = if ps.n > 0 { reg_binder_ty(src, len, tb, nd, param_ty(ps, 0)) } else { Reg { err: 0, tb: tb } };
   if r0.err != 0 { r0 }
   else {
      let r1 = if ps.n > 1 { reg_binder_ty(src, len, r0.tb, nd, param_ty(ps, 1)) } else { r0 };
      if r1.err != 0 { r1 }
      else {
         let r2 = if ps.n > 2 { reg_binder_ty(src, len, r1.tb, nd, param_ty(ps, 2)) } else { r1 };
         if r2.err != 0 { r2 }
         else if ps.n > 3 { reg_binder_ty(src, len, r2.tb, nd, param_ty(ps, 3)) }
         else { r2 }
      }
   }
}

// Every fn row's parameter list and body, in registration order — the
// params first, the lets after, declaration order exactly. rec<24>:
// `Table::MAX_ROWS` bounds the registered rows and `n` is never past it,
// the same walk `Recognize::fold_consts` takes over the const rows. The
// rows this walk APPENDS are kind 5 and carry no signature and no body, so
// it steps over its own output.
fn rec<24> reg_lists(src: Region, len: Int, tb: Table, nd: Int, i: Int) -> Reg {
   if i >= tb.n { Reg { err: 0, tb: tb } }
   else {
      let e = Table::row_of(tb, i);
      if e.kind != 3 { reg_lists(src, len, tb, nd, i + 1) }
      else {
         let ps = parse_params(src, len, Expect::kind(src, len, e.name.end, 42));
         let rp = if ps.bad { bad_reg() } else { reg_params(src, len, tb, nd, ps) };
         if rp.err != 0 { rp }
         else {
            let r = reg_lets(src, len, e.at, rp.tb, nd, 0);
            if r.err != 0 { r } else { reg_lists(src, len, r.tb, nd, i + 1) }
         }
      }
   }
}

// The one walk over the declarations: the records, then the consts, then the
// fns, each name taking one row — and then the instantiations, which have no
// declaration to walk and are read off the rows the first walk laid. It runs
// ONCE per program; every lookup afterwards is a row and not a scan.
fn register(src: Region, len: Int, sec: Int) -> Reg {
   let r = reg_records(src, len, sec, Table::empty_table(), 0);
   if r.err != 0 { r } else { reg_lists(src, len, r.tb, r.tb.n, 0) }
}

// ── reading a row's declaration in place ──────────────────────────────────
// A row carries WHERE its declaration stands, never a copy of it. These two
// read the fn header at a KNOWN position — a bounded read of four token
// shapes, never a walk over other declarations — and the registration pass
// reads it through the same two, so the header has one spelling (Law 2).

// The position just after a fn declaration's `{`, its name span given; -1
// when the header standing there has no shape.
fn fn_body_of(src: Region, len: Int, nm: Span) -> Int {
   let pl = Expect::kind(src, len, nm.end, 42);
   let ps = parse_params(src, len, pl);
   if ps.bad { 0 - 1 }
   else {
      let pa = Expect::kind(src, len, ps.after, 57);
      let pi = Expect::word(src, len, pa, "Int"::String);
      Expect::kind(src, len, pi, 40)
   }
}

fn fn_ref(src: Region, len: Int, tb: Table, sp: Span) -> FnRef {
   let e = Table::lookup(src, tb, sp);
   if e.kind != 3 { no_fref() }
   else {
      let ps = parse_params(src, len, Expect::kind(src, len, e.name.end, 42));
      if ps.bad { bad_fref() } else { FnRef { found: true, bad: false, ps: ps, body: e.at } }
   }
}

// ── the plex: one declaration, one Σ-offset law ───────────────────────────
// A record's row carries WHERE its field list stands, so the fields are read
// IN PLACE at a known position — the `fn_ref` idiom, never a copy. ONE walk
// spells the field grammar (`parse_fields`), read by Recognize's pass 1 and
// by registration alike; the TYPE law is separate from the grammar, because
// pass 1 has no table yet and registration does.
//
// THE LAYOUT LAW, one law, applied over rows:
//
//    width(f)      = 64            when f's declared type is `Int`
//                  = size(R)       when f's declared type is the record R
//    offset(f_i)   = Σ_{j<i} width(f_j)          bits, from the record's own
//    size(R)       = Σ_{j<n} width(f_j)          first bit
//
// Bits, not bytes: nothing rounds, nothing pads, nothing is slack, and the
// declared total is the actual total — both directions (Law 4). A field's
// type is `Int` or a record ALREADY REGISTERED when the declaration is read;
// every other spelling refuses (err 1). That order rule is not a
// convenience: it makes nesting acyclic structurally, so a record containing
// itself — directly or through any chain — has no size to compute and no way
// to be spelled (Law 1). The wider field roster extends this same law the
// way the scalar roster grew; nothing here is scaffolding.

fn bad_fields(e: Int) -> Fields =
   Fields { err: e, n: 0,
      f0: nil_span(), t0: nil_span(), f1: nil_span(), t1: nil_span(),
      f2: nil_span(), t2: nil_span(), f3: nil_span(), t3: nil_span(), after: 0 - 1 }

fn empty_fields() -> Fields = Fields { err: 0, n: 0,
   f0: nil_span(), t0: nil_span(), f1: nil_span(), t1: nil_span(),
   f2: nil_span(), t2: nil_span(), f3: nil_span(), t3: nil_span(), after: 0 }

fn add_field(fs: Fields, nm: Span, ty: Span) -> Fields =
   Fields { err: 0, n: fs.n + 1,
      f0: pick_span(fs.n, 0, nm, fs.f0), t0: pick_span(fs.n, 0, ty, fs.t0),
      f1: pick_span(fs.n, 1, nm, fs.f1), t1: pick_span(fs.n, 1, ty, fs.t1),
      f2: pick_span(fs.n, 2, nm, fs.f2), t2: pick_span(fs.n, 2, ty, fs.t2),
      f3: pick_span(fs.n, 3, nm, fs.f3), t3: pick_span(fs.n, 3, ty, fs.t3),
      after: fs.after }

fn close_fields(fs: Fields, after: Int) -> Fields =
   Fields { err: 0, n: fs.n, f0: fs.f0, t0: fs.t0, f1: fs.f1, t1: fs.t1,
      f2: fs.f2, t2: fs.t2, f3: fs.f3, t3: fs.t3, after: after }

fn field_name(fs: Fields, i: Int) -> Span {
   if i == 0 { fs.f0 } else if i == 1 { fs.f1 } else if i == 2 { fs.f2 } else { fs.f3 }
}

fn field_ty_span(fs: Fields, i: Int) -> Span {
   if i == 0 { fs.t0 } else if i == 1 { fs.t1 } else if i == 2 { fs.t2 } else { fs.t3 }
}

fn parse_fields(src: Region, len: Int, pos: Int) -> Fields =
   fields_from(src, len, pos, empty_fields())

// `NAME ':' NAME (',' NAME ':' NAME)* '}'` from just after the `{`. An
// EMPTY list is not a record: a plex with no field has no width, and a
// widthless value is not a value (err 1). rec<4>: `Table::MAX_FIELDS`
// refuses the fifth field before recursing, and the walk recurses only past
// a comma.
fn rec<4> fields_from(src: Region, len: Int, pos: Int, ac: Fields) -> Fields {
   if pos < 0 { bad_fields(1) }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) == 41 {
         if ac.n == 0 { bad_fields(1) } else { close_fields(ac, t.span.end) }
      }
      else if ac.n >= Table::MAX_FIELDS { bad_fields(17) }
      else if Lexer::kind_code(t.kind) != 1 { bad_fields(1) }
      else {
         let pc = Expect::kind(src, len, t.span.end, 51);
         if pc < 0 { bad_fields(1) }
         else {
            let ty = Lexer::next_token(src, len, pc);
            if Lexer::kind_code(ty.kind) != 1 { bad_fields(1) }
            else {
               let ac2 = add_field(ac, t.span, ty.span);
               let tn = Lexer::next_token(src, len, ty.span.end);
               let kn = Lexer::kind_code(tn.kind);
               if kn == 53 { fields_from(src, len, tn.span.end, ac2) }
               else if kn == 41 { close_fields(ac2, tn.span.end) }
               else { bad_fields(1) }
            }
         }
      }
   }
}

// A field name is unique inside its own record, so every `T::F` spelling
// names exactly one field. Six pairs is the whole envelope.
fn field_pair_dup(src: Region, fs: Fields, i: Int, j: Int) -> Bool {
   if fs.n <= j { false }
   else {
      let a = field_name(fs, i);
      let b = field_name(fs, j);
      Token::span_eq(src, a.start, a.end, b.start, b.end)
   }
}

fn fields_dup(src: Region, fs: Fields) -> Bool {
   let a = (field_pair_dup(src, fs, 0, 1) || field_pair_dup(src, fs, 0, 2)) || field_pair_dup(src, fs, 0, 3);
   let b = (field_pair_dup(src, fs, 1, 2) || field_pair_dup(src, fs, 1, 3)) || field_pair_dup(src, fs, 2, 3);
   a || b
}

// The TYPE law. `Int` is the leaf case; every other spelling must be a
// record row the table ALREADY holds.
fn field_is_int(src: Region, fs: Fields, i: Int) -> Bool =
   Token::span_is(src, field_ty_span(fs, i), "Int"::String)

fn field_rec(src: Region, tb: Table, fs: Fields, i: Int) -> Int {
   let k = Table::index_of(src, tb, field_ty_span(fs, i));
   if k < 0 { 0 - 1 } else if Table::row_of(tb, k).kind != 4 { 0 - 1 } else { k }
}

fn field_ty_ok(src: Region, tb: Table, fs: Fields, i: Int) -> Bool =
   (i >= fs.n) || (field_is_int(src, fs, i) || (field_rec(src, tb, fs, i) >= 0))

fn fields_ty_ok(src: Region, tb: Table, fs: Fields) -> Bool =
   (field_ty_ok(src, tb, fs, 0) && field_ty_ok(src, tb, fs, 1))
      && (field_ty_ok(src, tb, fs, 2) && field_ty_ok(src, tb, fs, 3))

// width, offset and size — the ONE Σ-law, spelled once.
fn field_w(src: Region, tb: Table, fs: Fields, i: Int) -> Int {
   if i >= fs.n { 0 }
   else if field_is_int(src, fs, i) { Table::ty_size(1) }
   else {
      let k = field_rec(src, tb, fs, i);
      if k < 0 { 0 } else { Table::row_of(tb, k).size }
   }
}

fn field_off(src: Region, tb: Table, fs: Fields, i: Int) -> Int {
   let a = if i > 0 { field_w(src, tb, fs, 0) } else { 0 };
   let b = if i > 1 { field_w(src, tb, fs, 1) } else { 0 };
   let c = if i > 2 { field_w(src, tb, fs, 2) } else { 0 };
   let d = if i > 3 { field_w(src, tb, fs, 3) } else { 0 };
   ((a + b) + c) + d
}

fn fields_size(src: Region, tb: Table, fs: Fields) -> Int = field_off(src, tb, fs, fs.n)

fn field_index(src: Region, fs: Fields, sp: Span) -> Int {
   if (fs.n > 0) && Token::span_eq(src, sp.start, sp.end, fs.f0.start, fs.f0.end) { 0 }
   else if (fs.n > 1) && Token::span_eq(src, sp.start, sp.end, fs.f1.start, fs.f1.end) { 1 }
   else if (fs.n > 2) && Token::span_eq(src, sp.start, sp.end, fs.f2.start, fs.f2.end) { 2 }
   else if (fs.n > 3) && Token::span_eq(src, sp.start, sp.end, fs.f3.start, fs.f3.end) { 3 }
   else { 0 - 1 }
}

fn no_field() -> Field =
   Field { found: false, index: 0 - 1, code: 0 - 1, row: 0 - 1, size: 0, offset: 0 }

// THE field-resolution law — the one both the fold and the emitter read.
// `e` is the record's row; the fields are parsed at `e.at`, in place, and
// the answer is computed there and never stored.
fn field_of(src: Region, len: Int, tb: Table, e: Entry, sp: Span) -> Field {
   if e.kind != 4 { no_field() }
   else {
      let fs = parse_fields(src, len, e.at);
      if fs.err != 0 { no_field() }
      else {
         let i = field_index(src, fs, sp);
         if i < 0 { no_field() }
         else {
            Field { found: true, index: i,
               code: if field_is_int(src, fs, i) { 1 } else { 0 },
               row: field_rec(src, tb, fs, i),
               size: field_w(src, tb, fs, i),
               offset: field_off(src, tb, fs, i) }
         }
      }
   }
}

fn proj_of(src: Region, len: Int, tb: Table, tsp: Span, fsp: Span) -> Field =
   field_of(src, len, tb, Table::lookup(src, tb, tsp), fsp)

// ── the plex literal, read in place ───────────────────────────────────────
// A literal carries its field words and WHERE each initializer stands; the
// initializer's extent is the skip's, measured from depth 0 because it
// measures its OWN envelope — the law a dead side and an uncalled body keep.

fn bad_lit(e: Int) -> Lit =
   Lit { err: e, n: 0, g0: nil_span(), q0: 0, g1: nil_span(), q1: 0,
      g2: nil_span(), q2: 0, g3: nil_span(), q3: 0, after: 0 - 1 }

fn empty_lit() -> Lit =
   Lit { err: 0, n: 0, g0: nil_span(), q0: 0, g1: nil_span(), q1: 0,
      g2: nil_span(), q2: 0, g3: nil_span(), q3: 0, after: 0 }

fn add_lit(lt: Lit, nm: Span, q: Int) -> Lit =
   Lit { err: 0, n: lt.n + 1,
      g0: pick_span(lt.n, 0, nm, lt.g0), q0: pick(lt.n, 0, q, lt.q0),
      g1: pick_span(lt.n, 1, nm, lt.g1), q1: pick(lt.n, 1, q, lt.q1),
      g2: pick_span(lt.n, 2, nm, lt.g2), q2: pick(lt.n, 2, q, lt.q2),
      g3: pick_span(lt.n, 3, nm, lt.g3), q3: pick(lt.n, 3, q, lt.q3),
      after: lt.after }

fn close_lit(lt: Lit, after: Int) -> Lit =
   Lit { err: 0, n: lt.n, g0: lt.g0, q0: lt.q0, g1: lt.g1, q1: lt.q1,
      g2: lt.g2, q2: lt.q2, g3: lt.g3, q3: lt.q3, after: after }

fn lit_name(lt: Lit, i: Int) -> Span {
   if i == 0 { lt.g0 } else if i == 1 { lt.g1 } else if i == 2 { lt.g2 } else { lt.g3 }
}

fn lit_pos(lt: Lit, i: Int) -> Int {
   if i == 0 { lt.q0 } else if i == 1 { lt.q1 } else if i == 2 { lt.q2 } else { lt.q3 }
}

fn lit_index(src: Region, lt: Lit, sp: Span) -> Int {
   if (lt.n > 0) && Token::span_eq(src, sp.start, sp.end, lt.g0.start, lt.g0.end) { 0 }
   else if (lt.n > 1) && Token::span_eq(src, sp.start, sp.end, lt.g1.start, lt.g1.end) { 1 }
   else if (lt.n > 2) && Token::span_eq(src, sp.start, sp.end, lt.g2.start, lt.g2.end) { 2 }
   else if (lt.n > 3) && Token::span_eq(src, sp.start, sp.end, lt.g3.start, lt.g3.end) { 3 }
   else { 0 - 1 }
}

fn lit_pair_dup(src: Region, lt: Lit, i: Int, j: Int) -> Bool {
   if lt.n <= j { false }
   else {
      let a = lit_name(lt, i);
      let b = lit_name(lt, j);
      Token::span_eq(src, a.start, a.end, b.start, b.end)
   }
}

fn lit_dup(src: Region, lt: Lit) -> Bool {
   let a = (lit_pair_dup(src, lt, 0, 1) || lit_pair_dup(src, lt, 0, 2)) || lit_pair_dup(src, lt, 0, 3);
   let b = (lit_pair_dup(src, lt, 1, 2) || lit_pair_dup(src, lt, 1, 3)) || lit_pair_dup(src, lt, 2, 3);
   a || b
}

fn parse_lit(src: Region, len: Int, pos: Int) -> Lit = lit_from(src, len, pos, empty_lit())

// `NAME ':' atom (',' NAME ':' atom)* '}'` from just after the `{`.
// rec<4>: four field slots, one per turn, `Table::MAX_FIELDS` exactly.
fn rec<4> lit_from(src: Region, len: Int, pos: Int, ac: Lit) -> Lit {
   if pos < 0 { bad_lit(1) }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) == 41 {
         if ac.n == 0 { bad_lit(1) } else { close_lit(ac, t.span.end) }
      }
      else if ac.n >= Table::MAX_FIELDS { bad_lit(1) }
      else if Lexer::kind_code(t.kind) != 1 { bad_lit(1) }
      else {
         let pc = Expect::kind(src, len, t.span.end, 51);
         if pc < 0 { bad_lit(1) }
         else {
            let pa = skip_atom_at(src, len, pc, 0);
            if pa < 0 { bad_lit(1) }
            else {
               let ac2 = add_lit(ac, t.span, pc);
               let tn = Lexer::next_token(src, len, pa);
               let kn = Lexer::kind_code(tn.kind);
               if kn == 53 { lit_from(src, len, tn.span.end, ac2) }
               else if kn == 41 { close_lit(ac2, tn.span.end) }
               else { bad_lit(1) }
            }
         }
      }
   }
}

// ── the list literal, read in place ───────────────────────────────────────
// A list literal carries at most `Table::MAX_LIST_N` elements, and no record
// of this compiler is that wide — nor should one be: `Lit`'s own law is that
// a literal is read WHERE IT STANDS and never copied, and sixteen positions
// copied into a record would be that copy sixteen times over (Law 2). So the
// two questions every reader asks are two walks over the ONE grammar
// `skip_elem` already spells: HOW MANY elements the literal writes, and WHERE
// element `i` stands. Both start just after the `[`, and an element's extent
// is the skip's, measured from depth 0 because it measures its OWN envelope —
// the law a literal's field initializer already keeps.
//
// rec<16>: `Table::MAX_LIST_N` elements is the literal's whole envelope — the
// skip refuses a seventeenth — so sixteen turns is the walk, exact both
// directions (Law 4).

fn rec<16> elem_len_from(src: Region, len: Int, pos: Int, n: Int) -> Int {
   if pos < 0 { 0 - 1 }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) == 45 { n }
      else if n >= Table::MAX_LIST_N { 0 - 1 }
      else {
         let e = skip_expr(src, len, pos);
         if e < 0 { 0 - 1 }
         else {
            let tn = Lexer::next_token(src, len, e);
            let kn = Lexer::kind_code(tn.kind);
            if kn == 53 { elem_len_from(src, len, tn.span.end, n + 1) }
            else if kn == 45 { n + 1 }
            else { 0 - 1 }
         }
      }
   }
}

// How many elements the literal at `at` WRITES — never how many the bound
// reserves: the two are different numbers and the bound is the maximum
// (docs/values.md). -1 is no literal at all.
fn elem_len_at(src: Region, len: Int, at: Int) -> Int = elem_len_from(src, len, at, 0)

fn rec<16> elem_pos_from(src: Region, len: Int, pos: Int, i: Int) -> Int {
   if pos < 0 { 0 - 1 }
   else if i == 0 { pos }
   else {
      let e = skip_expr(src, len, pos);
      if e < 0 { 0 - 1 }
      else {
         let tn = Lexer::next_token(src, len, e);
         if Lexer::kind_code(tn.kind) != 53 { 0 - 1 }
         else { elem_pos_from(src, len, tn.span.end, i - 1) }
      }
   }
}

// WHERE element `i` of the literal at `at` stands. The caller has already
// read `elem_len_at`, so `i` names an element the literal writes; -1 is the
// walk's own refusal on a literal that has no shape.
fn elem_pos_at(src: Region, len: Int, at: Int, i: Int) -> Int = elem_pos_from(src, len, at, i)

// WHERE the literal at `at` ENDS — the position past its `]`. It is the two
// walks above composed and no third walk over the same grammar: the LAST
// element's own position, its skip's extent, and the bracket that must stand
// there. An empty literal ends at its own `]`.
fn elem_after(src: Region, len: Int, at: Int, k: Int) -> Int =
   if k <= 0 { Expect::kind(src, len, at, 45) }
   else { Expect::kind(src, len, skip_expr(src, len, elem_pos_at(src, len, at, k - 1)), 45) }

// ── the record value: the literal folds, the path reads it ────────────────
// A record is NOT one number, so it has no value in the fold word: what
// folds is every one of its Int leaves, each at its own declaration's width.
// Both cycles below stand STRICTLY BELOW the eval cycle — an Int leaf's
// initializer is a decimal literal, so neither can re-enter `eval_expr_at`
// and neither moves a factor of the 729. Widening a leaf initializer past
// the literal is the wide-word slice's, not this one's: it would put a const
// chain under a field access and the envelope proof would have to be redone
// in the same commit (Law 4 forbids shipping the interim).

// One Int leaf: a decimal literal meeting `Int`'s declared width.
fn eval_leaf_at(src: Region, len: Int, pos: Int) -> EvalOut {
   let v = eval_int_lit(src, Lexer::next_token(src, len, pos));
   if v.err != 0 { v }
   else if !Table::fit_ok(1, v.value) { err_out(3) }
   else { v }
}

// The literal against its record's declaration, EXACTLY: every declared
// field spelled exactly once (under-cover and over-cover both refuse,
// Law 4), no field spelled twice (err 9), and every Int leaf folded at its
// declared width. Field ORDER is free — the bootstrap's own law, probed —
// because a field is named, not positioned; the LAYOUT's order is the
// declaration's and nothing else.
//
// The cycle {fold_lit_at, fold_lit_fields, fold_field_value}: a nested
// literal descends to a record registered strictly EARLIER, so nesting is at
// most `Table::MAX_RECORDS` deep by pigeonhole, and each level walks at most
// `Table::MAX_FIELDS` slots — 4 × 4 = 16 turns, rec<16>.
fn fold_lit_at(src: Region, len: Int, tb: Table, e: Entry, at: Int) -> EvalOut {
   let fs = parse_fields(src, len, e.at);
   if fs.err != 0 { err_out(fs.err) }
   else {
      let lt = parse_lit(src, len, at);
      if lt.err != 0 { err_out(lt.err) }
      else if lit_dup(src, lt) { err_out(9) }
      else if lt.n != fs.n { err_out(1) }
      else { fold_lit_fields(src, len, tb, fs, lt, 0, lt.after) }
   }
}

fn rec<16> fold_lit_fields(src: Region, len: Int, tb: Table, fs: Fields, lt: Lit, i: Int, after: Int) -> EvalOut {
   if i >= fs.n { ok_out(0, after) }
   else {
      let j = lit_index(src, lt, field_name(fs, i));
      if j < 0 { err_out(1) }
      else {
         let r = fold_field_value(src, len, tb, fs, i, lit_pos(lt, j));
         if r.err != 0 { r } else { fold_lit_fields(src, len, tb, fs, lt, i + 1, after) }
      }
   }
}

// WHERE a record value's literal field list stands: past its head NAME and
// its `{`, -1 when no literal stands at `q`. The head's own name is checked
// where the value is JUDGED (`fold_rec_value`) and settled by the time any
// read walks it, so a read asks this walk for the position and nothing more.
fn rec_lit_at(src: Region, len: Int, q: Int) -> Int =
   Expect::kind(src, len, Lexer::next_token(src, len, q).span.end, 40)

// A record-typed value's initializer is THAT record's own literal, head and
// all, checked by this same law — one law, applied over rows. `k` is the row
// the head must spell; -1, the absence, is the shape refusal.
fn fold_rec_value(src: Region, len: Int, tb: Table, k: Int, q: Int) -> EvalOut {
   if k < 0 { err_out(1) }
   else {
      let e2 = Table::row_of(tb, k);
      let hd = Lexer::next_token(src, len, q);
      if Lexer::kind_code(hd.kind) != 1 { err_out(1) }
      else if !Token::span_eq(src, hd.span.start, hd.span.end, e2.name.start, e2.name.end) { err_out(1) }
      else {
         let pb = rec_lit_at(src, len, q);
         if pb < 0 { err_out(1) } else { fold_lit_at(src, len, tb, e2, pb) }
      }
   }
}

// A record-typed FIELD's initializer reads that law through the field
// roster; a list ELEMENT reads it through the element roster
// (`fold_elem_value`), and neither spells the literal walk a second time.
fn fold_field_value(src: Region, len: Int, tb: Table, fs: Fields, i: Int, q: Int) -> EvalOut {
   if field_is_int(src, fs, i) { eval_leaf_at(src, len, q) }
   else { fold_rec_value(src, len, tb, field_rec(src, tb, fs, i), q) }
}

// ── the list value: the literal folds, the index reads it ─────────────────
// A list is no more one number than a record is: what folds is every ELEMENT
// the literal writes, each at the element type's own declared width — the
// literal law one axis over, the element roster read where the field roster
// stands. The BOUND is a maximum, so a literal SHORTER than it is the shape
// and a literal LONGER than it is not: over-cover is as wrong as under
// (Law 4), and what the literal leaves unwritten the reservation carries as
// zero.
//
// rec<16>: `Table::MAX_LIST_N` elements, one per turn. The cycle it enters —
// a record element's own literal — is the record cycle, which stands strictly
// below this walk and never calls back into it (a field's declared type is
// `Int` or a record, never a list).
fn rec<16> fold_elems(src: Region, len: Int, tb: Table, e: Entry, at: Int, k: Int, i: Int) -> EvalOut {
   if i >= k { ok_out(0, at) }
   else {
      let q = elem_pos_at(src, len, at, i);
      if q < 0 { err_out(1) }
      else {
         let r = fold_elem_value(src, len, tb, e, q);
         if r.err != 0 { r } else { fold_elems(src, len, tb, e, at, k, i + 1) }
      }
   }
}

// ONE element's initializer at its declared type: the `Int` leaf's decimal,
// or the element record's own literal. `fold_field_value`'s law, one axis
// over — a field reads its declaration to judge its initializer, an element
// reads its list row's `erow`, which is the very same number `Field.row` is.
fn fold_elem_value(src: Region, len: Int, tb: Table, e: Entry, q: Int) -> EvalOut {
   if e.erow < 0 { eval_leaf_at(src, len, q) } else { fold_rec_value(src, len, tb, e.erow, q) }
}

// THE list literal law, spelled once — `fold_lit_at`'s twin: the literal at
// `at` against list row `e`, every element judged at the element type's own
// declared width, a literal SHORTER than the bound admitted and one LONGER
// refused (Law 4; the bound is a maximum, docs/values.md). The value is the
// count the literal WRITES — the one number a reader needs afterwards, and
// the one the reservation's zeros begin at — and `after` is the position past
// the `]`. The fold's binder reads it and the emitter reads it, so a literal
// is judged in ONE place and laid in another (Law 2).
fn fold_list_at(src: Region, len: Int, tb: Table, e: Entry, at: Int) -> EvalOut {
   let k = elem_len_at(src, len, at);
   let ps = elem_after(src, len, at, k);
   if (k < 0) || (k > e.n) { err_out(1) }
   else if ps < 0 { err_out(1) }
   else {
      let r = fold_elems(src, len, tb, e, at, k, 0);
      if r.err != 0 { r } else { ok_out(k, ps) }
   }
}

// `('.' NAME)+` against a record binding: each link resolves in the row's
// own field list (the ONE law, `field_of`) and reads the matching
// initializer in the literal, in place. A record-typed link descends into
// its own literal; an Int link is the number, and it must be the LAST link
// — an Int has no fields, and a record is not one number, so a path that
// stops on a record refuses too (err 1), both directions.
//
// `at` -1 is the LITERAL'S ABSENCE — a list element inside the bound that the
// literal never wrote. The reservation is laid whole, so every leaf under
// such a value is ZERO, and the path is checked against the DECLARATION,
// which is the only thing there is to check it against. One walk, one law:
// what the literal carries is the number, and what it does not carry is the
// number the reservation carries.
//
// rec<4>: each descent names a record registered strictly earlier, so
// `Table::MAX_RECORDS` links is the whole envelope, exactly as `skip_dots`
// measures it.
// WHERE field `sp`'s own initializer stands in the literal at `at`, -1 when
// the literal has no shape or does not spell that field.
fn path_slot(src: Region, len: Int, at: Int, sp: Span) -> Int {
   let lt = parse_lit(src, len, at);
   if lt.err != 0 { 0 - 1 }
   else {
      let j = lit_index(src, lt, sp);
      if j < 0 { 0 - 1 } else { lit_pos(lt, j) }
   }
}

// The Int leaf a path ends on: the number its own initializer spells, or —
// where `at` is the absence — ZERO, the reservation's own value.
fn path_leaf(src: Region, len: Int, at: Int, sp: Span) -> EvalOut {
   if at < 0 { ok_out(0, sp.end) }
   else {
      let q = path_slot(src, len, at, sp);
      if q < 0 { err_out(1) }
      else {
         let v = eval_leaf_at(src, len, q);
         if v.err != 0 { v } else { ok_out(v.value, sp.end) }
      }
   }
}

fn rec<4> eval_path_at(src: Region, len: Int, tb: Table, row: Int, at: Int, pos: Int) -> EvalOut {
   let dt = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(dt.kind) != 54 { err_out(1) }
   else {
      let ft = Lexer::next_token(src, len, dt.span.end);
      if Lexer::kind_code(ft.kind) != 1 { err_out(1) }
      else {
         let f = field_of(src, len, tb, Table::row_of(tb, row), ft.span);
         let more = Lexer::kind_code(Lexer::next_token(src, len, ft.span.end).kind) == 54;
         if !f.found { err_out(1) }
         else if f.row < 0 {
            if more { err_out(1) } else { path_leaf(src, len, at, ft.span) }
         }
         else if !more { err_out(1) }
         else if at < 0 { eval_path_at(src, len, tb, f.row, 0 - 1, ft.span.end) }
         else {
            let q = path_slot(src, len, at, ft.span);
            if q < 0 { err_out(1) }
            else {
               let pb = rec_lit_at(src, len, q);
               if pb < 0 { err_out(1) }
               else { eval_path_at(src, len, tb, f.row, pb, ft.span.end) }
            }
         }
      }
   }
}

// ── one visibility set, no shadowing (Law 2) ──────────────────────────────

fn dup_binding(src: Region, cx: Cx, sp: Span) -> Bool =
   (frame_index(src, cx.fr, sp) >= 0) || Table::has(src, cx.tb, sp)

fn param_pair_dup(src: Region, ps: Params, i: Int, j: Int) -> Bool {
   if ps.n <= j { false }
   else {
      let a = param_span(ps, i);
      let b = param_span(ps, j);
      Token::span_eq(src, a.start, a.end, b.start, b.end)
   }
}

fn param_declared(src: Region, tb: Table, ps: Params, i: Int) -> Bool {
   if ps.n <= i { false } else { Table::has(src, tb, param_span(ps, i)) }
}

// A param may not repeat another param or any name the table knows — the
// consts, the fns and the scalar leaves are one visibility set.
fn params_dup(src: Region, tb: Table, ps: Params) -> Bool {
   let a = (param_pair_dup(src, ps, 0, 1) || param_pair_dup(src, ps, 0, 2)) || param_pair_dup(src, ps, 0, 3);
   let b = (param_pair_dup(src, ps, 1, 2) || param_pair_dup(src, ps, 1, 3)) || param_pair_dup(src, ps, 2, 3);
   let c = (param_declared(src, tb, ps, 0) || param_declared(src, tb, ps, 1))
      || (param_declared(src, tb, ps, 2) || param_declared(src, tb, ps, 3));
   (a || b) || c
}

// ── the evaluator ─────────────────────────────────────────────────────────

// An argument slot carries its number AND its one fact of kind — `r`, the
// `Slots.r` law verbatim: -1 says the argument is a NUMBER and `a` is the
// number; a kind-5 row index says it is a LIST BINDING that crossed as
// itself, and `a` is where its literal's elements stand.
record Args {
   err: Int, done: Bool, n: Int,
   a0: Int, a1: Int, a2: Int, a3: Int,
   r0: Int, r1: Int, r2: Int, r3: Int,
   after: Int,
}

record ArgStep { err: Int, done: Bool, has: Bool, value: Int, row: Int, after: Int }

record Widen { found: Bool, form: Bool, name: Span, after: Int }

fn no_args() -> Args =
   Args {
      err: 0, done: false, n: 0,
      a0: 0, a1: 0, a2: 0, a3: 0,
      r0: 0 - 1, r1: 0 - 1, r2: 0 - 1, r3: 0 - 1,
      after: 0,
   }

fn err_args(e: Int) -> Args =
   Args {
      err: e, done: true, n: 0,
      a0: 0, a1: 0, a2: 0, a3: 0,
      r0: 0 - 1, r1: 0 - 1, r2: 0 - 1, r3: 0 - 1,
      after: 0,
   }

fn push_arg(ac: Args, s: ArgStep) -> Args {
   if s.err != 0 { err_args(s.err) }
   else {
      Args {
         err: 0,
         done: s.done,
         n: if s.has { ac.n + 1 } else { ac.n },
         a0: pick(ac.n, 0, s.value, ac.a0),
         a1: pick(ac.n, 1, s.value, ac.a1),
         a2: pick(ac.n, 2, s.value, ac.a2),
         a3: pick(ac.n, 3, s.value, ac.a3),
         r0: pick(ac.n, 0, s.row, ac.r0),
         r1: pick(ac.n, 1, s.row, ac.r1),
         r2: pick(ac.n, 2, s.row, ac.r2),
         r3: pick(ac.n, 3, s.row, ac.r3),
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

fn arg_row(ac: Args, i: Int) -> Int {
   if i == 0 { ac.r0 }
   else if i == 1 { ac.r1 }
   else if i == 2 { ac.r2 }
   else { ac.r3 }
}

// One param binding: an argument that crossed as a row binds as that row's
// value — `bind_rec`, the list binder's own binding — and a number binds as
// the number.
fn bind_arg(f: Slots, sp: Span, ac: Args, i: Int) -> Slots {
   if arg_row(ac, i) >= 0 { bind_rec(f, sp, arg_value(ac, i), arg_row(ac, i)) }
   else { bind(f, sp, arg_value(ac, i)) }
}

// The callee's frame: exactly the param bindings, in declaration order.
fn build_frame(ps: Params, ac: Args) -> Slots {
   let f0 = empty_frame();
   let f1 = if ps.n > 0 { bind_arg(f0, param_span(ps, 0), ac, 0) } else { f0 };
   let f2 = if ps.n > 1 { bind_arg(f1, param_span(ps, 1), ac, 1) } else { f1 };
   let f3 = if ps.n > 2 { bind_arg(f2, param_span(ps, 2), ac, 2) } else { f2 };
   if ps.n > 3 { bind_arg(f3, param_span(ps, 3), ac, 3) } else { f3 }
}

fn no_widen() -> Widen = Widen { found: false, form: false, name: nil_span(), after: 0 }

// `'(' inner ')' '::' tyword` — the ascription atom, told from a grouping by
// lookahead alone. `pos` is just after the open paren.
//
// `found` is the ONE member this fold computes: a bare NAME under `Int`, the
// narrow-const widening. `form` is the WHOLE production the skip walks — a
// qualified call as the inner, `usize` as the word — and eval refuses every
// other member of it with err 1. That refusal moves no program's verdict:
// the skip refused these spellings before the production grew, and eval
// never runs on a program pass 1 refused.
fn widen_head(src: Region, len: Int, pos: Int) -> Widen {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) != 1 { no_widen() }
   else {
      let pi = qcall_tail_at(src, len, t.span.end, 0);
      let p1 = Expect::kind(src, len, pi, 43);
      let p2 = Expect::kind(src, len, p1, 50);
      let p3 = Expect::word(src, len, p2, "Int"::String);
      let pw = ty_tail_word(src, len, p2);
      if pw < 0 { no_widen() }
      else if (pi == t.span.end) && (p3 >= 0) { Widen { found: true, form: true, name: t.span, after: p3 } }
      else { Widen { found: false, form: true, name: nil_span(), after: pw } }
   }
}

// Which law a const reference must meet, by the position it stands in:
//
//   0  a bare name in a const initializer — the same CLASS as the context;
//      inside the NUMBER class every pair is legal, the width being the
//      DECLARING site's business (probe: `const A: Int = 4; const B: u8 = A;`
//      is 4, and `const A: Int = 300; const B: u8 = A;` refuses at B).
//   1  a bare name in a fn body — an Int const, exactly (probe: a bare i16
//      in a body is the bootstrap's E0722).
//   2  the widening atom `(NAME)::Int` — a NUMBER const of a BYTE-OR-WIDER
//      width. An Int const is already the exit width (existing law), and a
//      `bit` does not reach Int either: the probe is the bootstrap's own
//      E0722 on `(A)::Int` for `const A: bit = 1;`, exactly as for a Bool.
//      A bit is a NUMBER — its literals are 0 and 1 under the same width
//      law — and it is still unobservable in an Int exit; the two facts do
//      not collide, they are the value world and the exit world.
//
// A class crossing is a refusal in every one of the three (Law 4): a Bool
// or a Char never becomes a number, here or under the widening.
fn ref_ok(code: Int, ty: Int, mode: Int) -> Bool {
   if mode == 1 { code == 1 }
   else if mode == 2 { (Table::is_number(code) && (code != 1)) && (code != 12) }
   else { Table::is_number(code) && Table::is_number(ty) }
}

// The eval cycle {eval_expr_at, eval_mul_at, eval_atom_at, eval_const_at,
// eval_call_at, collect_args, eval_arg_at, eval_body_at, eval_if_at,
// eval_else_at, eval_cond_at, eval_cand_at, eval_cprim_at, eval_tatom_at}.
// Its price is Σ(member frames) × (N + 1), so N + 1 is the greatest number
// of turns any one member takes on a single path:
//
//    (MAX_PD + 1)      = 9   nesting levels inside ONE expression
//  × (MAX_CHAIN + 1)   = 9   the expression plus 8 const-init expressions
//  × (MAX_CALL + 1)    = 9   the body plus 8 nested callee bodies
//  ────────────────────────
//    729 turns         ⇒  rec<728>
//
// Every guard — err 8, err 6, err 10 — fires strictly inside its factor, so
// no input reaches the reservation. The `if` vertical ADDED six members and
// moved no factor. A nesting now counts an `if`, each `else if` arm and each
// truth grouping as well as a paren and an argument list, and every one of
// them passes the SAME paren-depth guard before it deepens, so 9 levels
// still bound the turns each member takes. A comparison's two operands are
// SEQUENTIAL, not nested — one turn of eval_expr_at each, on paths that do
// not overlap — and a dead side never enters this cycle at all: it is walked
// by the skip's, which is a cycle strictly below this one on the stack.
//
// The LIST vertical added ONE member — `eval_index_at`, the index expression
// between the brackets — and moved no factor either: the brackets ARE a
// nesting and pass the SAME guard before they deepen, which is the law the
// skip's own `path_index_at` keeps. What the index READS is no member of
// this cycle at all: an element is a literal, and a literal folds in the
// record cycle strictly below.
fn rec<728> eval_expr_at(src: Region, len: Int, pos: Int, cx: Cx) -> EvalOut {
   let l = eval_mul_at(src, len, pos, cx);
   if l.err != 0 { l }
   else {
      let t = Lexer::next_token(src, len, l.after);
      let op = op_char(src, t);
      if !is_add_op(op) { l }
      else {
         let r = eval_mul_at(src, len, t.span.end, cx);
         if r.err != 0 { r } else { apply_add(op, l.value, r.value, r.after) }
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
         if r.err != 0 { r } else { apply_mul(op, l.value, r.value, r.after) }
      }
   }
}

fn eval_atom_at(src: Region, len: Int, pos: Int, cx: Cx) -> EvalOut {
   let t = Lexer::next_token(src, len, pos);
   let k = Lexer::kind_code(t.kind);
   if k == 2 { eval_int_lit(src, t) }
   else if k == 1 {
      let t2 = Lexer::next_token(src, len, t.span.end);
      let k2 = Lexer::kind_code(t2.kind);
      // A qualified call and a plex literal are the skip's declared
      // superset and no value of this fold: each names a RUNTIME construct
      // the emitter compiles, so each is err 1 here — the verdict the skip
      // itself carried before the production grew.
      if k2 == 50 { err_out(1) }
      else if (k2 == 40) && region_head_at(src, len, t.span.end) { err_out(1) }
      else if k2 == 54 {
         // A field-access path: its head is a RECORD binding of this frame
         // and nothing else — a number has no fields, and no declaration of
         // the shape carries a record but a `let`. A LIST binding's row is no
         // record row, so `field_of` answers the absence for it and the
         // refusal is the one fact it already was (Law 2).
         let i = frame_index(src, cx.fr, t.span);
         if i < 0 { err_out(1) }
         else {
            let r = slot_row(cx.fr, i);
            if r < 0 { err_out(1) }
            else { eval_path_at(src, len, cx.tb, r, slot_value(cx.fr, i), t.span.end) }
         }
      }
      else if k2 == 44 {
         // An index path: its head is a LIST binding of this frame and
         // nothing else — a number has no elements and a record has no index.
         // The brackets ARE a nesting, guarded before the descent, exactly as
         // the skip's `path_index_at` measures them.
         let i = frame_index(src, cx.fr, t.span);
         if i < 0 { err_out(1) }
         else {
            let r = slot_row(cx.fr, i);
            if r < 0 { err_out(1) }
            else if Table::row_of(cx.tb, r).kind != 5 { err_out(1) }
            else if cx.pd >= MAX_PD { err_out(8) }
            else { eval_index_at(src, len, deeper(cx), r, slot_value(cx.fr, i), t2.span.end) }
         }
      }
      else if k2 == 42 {
         if !cx.in_fn { err_out(1) }
         else if cx.pd >= MAX_PD { err_out(8) }
         else {
            let fr = fn_ref(src, len, cx.tb, t.span);
            if fr.bad { err_out(1) }
            else if !fr.found { err_out(1) }
            else { eval_call_at(src, len, t2.span.end, deeper(cx), fr) }
         }
      }
      else {
         let i = frame_index(src, cx.fr, t.span);
         // A record binding is not ONE number: a bare record name in number
         // position refuses (err 1), and only a field access reads it.
         if (i >= 0) && (slot_row(cx.fr, i) >= 0) { err_out(1) }
         else if i >= 0 { ok_out(slot_value(cx.fr, i), t.span.end) }
         else {
            let r = eval_const_at(src, len, cx, t.span, if cx.in_fn { 1 } else { 0 });
            if r.err != 0 { r } else { ok_out(r.value, t.span.end) }
         }
      }
   }
   else if k == 42 {
      let w = widen_head(src, len, t.span.end);
      if w.found {
         if cx.ty != 1 { err_out(1) }
         else {
            let r = eval_const_at(src, len, cx, w.name, 2);
            if r.err != 0 { r } else { ok_out(r.value, w.after) }
         }
      }
      else if w.form { err_out(1) }
      else if cx.pd >= MAX_PD { err_out(8) }
      else {
         let inner = eval_expr_at(src, len, t.span.end, deeper(cx));
         if inner.err != 0 { inner }
         else {
            let pr = Expect::kind(src, len, inner.after, 43);
            if pr < 0 { err_out(1) } else { ok_out(inner.value, pr) }
         }
      }
   }
   else if k == 136 {
      if !cx.in_fn { err_out(1) }
      else if cx.pd >= MAX_PD { err_out(8) }
      else { eval_if_at(src, len, t.span.end, deeper(cx)) }
   }
   else { err_out(1) }
}

// ── the index: one projection over a list binding ─────────────────────────
// `NAME '[' expr ']' ('.' NAME)*`. The index is a number the compiler
// computes from source (Law 1) and it stands inside the DECLARED bound:
// `0..n-1`, and outside it err 15 — the shared table's envelope row, the
// carve's and the byte read's own, because it is the same fact and a
// diagnostic carries one (Law 2).
//
// INSIDE the bound every index is a number this fold computes, and which
// number is the row's own law: an element the literal wrote folds where it
// stands, and one it did not is ZERO. That is not a convenience — the
// reservation the bound names is laid whole, so the zero is the value that IS
// there, and the emitted path reads the very same zero out of the very same
// slot.
fn eval_index_at(src: Region, len: Int, cx: Cx, row: Int, at: Int, pos: Int) -> EvalOut {
   let ix = eval_expr_at(src, len, pos, cx);
   if ix.err != 0 { ix }
   else {
      let pc = Expect::kind(src, len, ix.after, 45);
      let e = Table::row_of(cx.tb, row);
      let k = elem_len_at(src, len, at);
      if pc < 0 { err_out(1) }
      else if k < 0 { err_out(1) }
      else if (ix.value < 0) || (ix.value >= e.n) { err_out(15) }
      else if ix.value >= k { eval_elem_zero(src, len, cx.tb, e, pc) }
      else {
         let q = elem_pos_at(src, len, at, ix.value);
         if q < 0 { err_out(1) }
         else { eval_elem_at(src, len, cx.tb, e, q, pc) }
      }
   }
}

// The element standing at `q`, and the path that may follow the `]`. An `Int`
// element is the number its decimal spells and has no field to descend into;
// a record element is not one number, so the path is what reads it — the
// record binding's own reader, entered at that element's own literal.
fn eval_elem_at(src: Region, len: Int, tb: Table, e: Entry, q: Int, pc: Int) -> EvalOut {
   let more = Lexer::kind_code(Lexer::next_token(src, len, pc).kind) == 54;
   if e.erow < 0 {
      if more { err_out(1) }
      else {
         let v = eval_leaf_at(src, len, q);
         if v.err != 0 { v } else { ok_out(v.value, pc) }
      }
   }
   else if !more { err_out(1) }
   else {
      let pb = rec_lit_at(src, len, q);
      if pb < 0 { err_out(1) } else { eval_path_at(src, len, tb, e.erow, pb, pc) }
   }
}

// An element inside the bound the literal never wrote: zero in every leaf,
// and its path read against the DECLARATION — `eval_path_at` with the
// literal's absence, the same walk and the same law.
fn eval_elem_zero(src: Region, len: Int, tb: Table, e: Entry, pc: Int) -> EvalOut {
   let more = Lexer::kind_code(Lexer::next_token(src, len, pc).kind) == 54;
   if e.erow < 0 { if more { err_out(1) } else { ok_out(0, pc) } }
   else if !more { err_out(1) }
   else { eval_path_at(src, len, tb, e.erow, 0 - 1, pc) }
}

// ── the choice ────────────────────────────────────────────────────────────
// A dead side is judged by SHAPE alone: the skip walks it and its verdict —
// never a value — is what the fold reports. The two refusals map onto the
// error table without a new code: -2 is the nesting envelope, every other
// negative is the shape. A dead side starts at paren depth 0 because it
// measures its OWN envelope, exactly as an uncalled fn body does.
fn skip_verdict(p: Int) -> EvalOut = if p == (0 - 2) { err_out(8) } else { err_out(1) }

// `cond '{' expr '}' 'else' arm` from just after the `if` keyword. `cx` is
// already one nesting deeper — the condition and both branches stand at this
// level, and each `else if` arm takes one more.
fn eval_if_at(src: Region, len: Int, pos: Int, cx: Cx) -> EvalOut {
   let c = eval_cond_at(src, len, pos, cx);
   if c.err != 0 { c }
   else {
      let pb = Expect::kind(src, len, c.after, 40);
      if pb < 0 { err_out(1) }
      else if c.value == 1 {
         let th = eval_expr_at(src, len, pb, cx);
         if th.err != 0 { th }
         else {
            let pc = Expect::kind(src, len, th.after, 41);
            let pl = Expect::kind(src, len, pc, 137);
            if pl < 0 { err_out(1) }
            else {
               let d = skip_else(src, len, pl);
               if d < 0 { skip_verdict(d) } else { ok_out(th.value, d) }
            }
         }
      }
      else {
         let d = skip_expr(src, len, pb);
         if d < 0 { skip_verdict(d) }
         else {
            let pc = Expect::kind(src, len, d, 41);
            let pl = Expect::kind(src, len, pc, 137);
            if pl < 0 { err_out(1) } else { eval_else_at(src, len, pl, cx) }
         }
      }
   }
}

// The `else` tail the condition selected: another arm — one nesting deeper,
// guarded first — or the final branch. `pos` is just after the `else`.
fn eval_else_at(src: Region, len: Int, pos: Int, cx: Cx) -> EvalOut {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) == 136 {
      if cx.pd >= MAX_PD { err_out(8) }
      else { eval_if_at(src, len, t.span.end, deeper(cx)) }
   }
   else {
      let pb = Expect::kind(src, len, pos, 40);
      if pb < 0 { err_out(1) }
      else {
         let r = eval_expr_at(src, len, pb, cx);
         if r.err != 0 { r }
         else {
            let pc = Expect::kind(src, len, r.after, 41);
            if pc < 0 { err_out(1) } else { ok_out(r.value, pc) }
         }
      }
   }
}

// ── the condition tiers: 0 and 1 in the fold word ─────────────────────────
// ONE operator per level, as everywhere in this grammar: a second `||` or
// `&&` is not the shape and the walk stops, leaving the caller's next
// expectation to refuse the leftover position.
//
// A settled left operand SKIPS its right one: the value is already known, so
// the right side is walked for its shape and nothing else.
fn eval_cond_at(src: Region, len: Int, pos: Int, cx: Cx) -> EvalOut {
   let l = eval_cand_at(src, len, pos, cx);
   if l.err != 0 { l }
   else {
      let t = Lexer::next_token(src, len, l.after);
      if !glyph2_is(src, t, 124, 124) { l }
      else if l.value == 1 {
         let d = skip_cand(src, len, t.span.end);
         if d < 0 { skip_verdict(d) } else { ok_out(1, d) }
      }
      else { eval_cand_at(src, len, t.span.end, cx) }
   }
}

fn eval_cand_at(src: Region, len: Int, pos: Int, cx: Cx) -> EvalOut {
   let l = eval_cprim_at(src, len, pos, cx);
   if l.err != 0 { l }
   else {
      let t = Lexer::next_token(src, len, l.after);
      if !glyph2_is(src, t, 38, 38) { l }
      else if l.value == 0 {
         let d = skip_cprim(src, len, t.span.end);
         if d < 0 { skip_verdict(d) } else { ok_out(0, d) }
      }
      else { eval_cprim_at(src, len, t.span.end, cx) }
   }
}

// One truth primary, dispatched with ONE skip and no backtracking past it:
// `!` is the prefix, a walked number expression with a comparator after it
// is the comparison, a walked one WITHOUT is a truth atom standing where the
// skip's superset let it stand, and a `(` no number expression can walk is
// the truth grouping. Both comparison operands are NUMBER — the classes
// never mix, so `(1 < 2) == true` is no shape of this grammar and reaches no
// arm here.
fn eval_cprim_at(src: Region, len: Int, pos: Int, cx: Cx) -> EvalOut {
   let t = Lexer::next_token(src, len, pos);
   if op_char(src, t) == 33 {
      let v = eval_tatom_at(src, len, t.span.end, cx);
      if v.err != 0 { v } else { ok_out(1 - v.value, v.after) }
   }
   else {
      let e = skip_expr(src, len, pos);
      if e < 0 {
         if Lexer::kind_code(t.kind) != 42 { err_out(1) }
         else { eval_tatom_at(src, len, pos, cx) }
      }
      else {
         let c = cmp_op_at(src, len, e);
         if c.code == 0 { eval_tatom_at(src, len, pos, cx) }
         else {
            let l = eval_expr_at(src, len, pos, cx);
            if l.err != 0 { l }
            else {
               let r = eval_expr_at(src, len, c.after, cx);
               if r.err != 0 { r } else { ok_out(compare(c.code, l.value, r.value), r.after) }
            }
         }
      }
   }
}

// `true` | `false` | a Bool const's name | `'(' cond ')'`. The first three
// are eval_truth_at's whole business, so they are delegated to it — a cycle
// strictly BELOW this one on the stack, entered with a fresh const chain,
// and the one direction between the two.
fn eval_tatom_at(src: Region, len: Int, pos: Int, cx: Cx) -> EvalOut {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) != 42 { eval_truth_at(src, len, pos, cx.tb, 0) }
   else if cx.pd >= MAX_PD { err_out(8) }
   else {
      let inner = eval_cond_at(src, len, t.span.end, deeper(cx));
      if inner.err != 0 { inner }
      else {
         let pr = Expect::kind(src, len, inner.after, 43);
         if pr < 0 { err_out(1) } else { ok_out(inner.value, pr) }
      }
   }
}

// A NUMBER const reference: `mode` names the law it must meet (`ref_ok`).
// The referenced initializer folds in ITS OWN declared context and meets ITS
// OWN declared width here — the declaration site is the one place a value
// fits, both directions (Law 4). `after` is the caller's to set; the value
// is the initializer's.
fn eval_const_at(src: Region, len: Int, cx: Cx, sp: Span, mode: Int) -> EvalOut {
   if cx.chain >= MAX_CHAIN { err_out(6) }
   else {
      let cr = Table::lookup(src, cx.tb, sp);
      if cr.kind != 2 { err_out(1) }
      else if !ref_ok(cr.code, cx.ty, mode) { err_out(1) }
      else {
         let r = eval_expr_at(src, len, cr.at, const_cx(cx, cr.code));
         if r.err != 0 { r }
         else if !Table::fit_ok(cr.code, r.value) { err_out(3) }
         else { r }
      }
   }
}

// The ONE lookahead that tells a LIST argument: a bare NAME standing whole
// before `,` or `)` whose binding is a kind-5 row of this frame — the slot
// index, or -1. Everything else — a bare record name, an index path, any
// expression — is the fold's own business and falls through unchanged.
fn arg_list_at(src: Region, len: Int, pos: Int, cx: Cx) -> Int {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) != 1 { 0 - 1 }
   else {
      let kn = Lexer::kind_code(Lexer::next_token(src, len, t.span.end).kind);
      if (kn != 53) && (kn != 43) { 0 - 1 }
      else {
         let i = frame_index(src, cx.fr, t.span);
         if i < 0 { 0 - 1 }
         else if slot_row(cx.fr, i) < 0 { 0 - 1 }
         else if Table::row_of(cx.tb, slot_row(cx.fr, i)).kind != 5 { 0 - 1 }
         else { i }
      }
   }
}

// One argument slot, evaluated in the CALLER's context. A LIST BINDING
// crosses AS ITSELF — its row and where its literal stands, both numbers the
// compiler already computed — because a list is not one number and this path
// computes no memory to copy it through. Every other argument is the number
// `eval_expr_at` folds, and `row` -1 says so.
fn eval_arg_at(src: Region, len: Int, pos: Int, cx: Cx, first: Bool) -> ArgStep {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) == 43 {
      // `)` at an argument position is the EMPTY list and nothing else:
      // after a comma it is `f(1,)`, and a trailing comma is not the
      // declared grammar — the skip's superset takes it, eval refuses it.
      if first { ArgStep { err: 0, done: true, has: false, value: 0, row: 0 - 1, after: t.span.end } }
      else { ArgStep { err: 1, done: true, has: false, value: 0, row: 0 - 1, after: 0 } }
   }
   else {
      let li = arg_list_at(src, len, pos, cx);
      if li >= 0 {
         let tn = Lexer::next_token(src, len, t.span.end);
         ArgStep {
            err: 0,
            done: Lexer::kind_code(tn.kind) == 43,
            has: true,
            value: slot_value(cx.fr, li),
            row: slot_row(cx.fr, li),
            after: tn.span.end,
         }
      }
      else {
         let v = eval_expr_at(src, len, pos, cx);
         if v.err != 0 { ArgStep { err: v.err, done: true, has: false, value: 0, row: 0 - 1, after: 0 } }
         else {
            let tn = Lexer::next_token(src, len, v.after);
            let kn = Lexer::kind_code(tn.kind);
            if kn == 53 { ArgStep { err: 0, done: false, has: true, value: v.value, row: 0 - 1, after: tn.span.end } }
            else if kn == 43 { ArgStep { err: 0, done: true, has: true, value: v.value, row: 0 - 1, after: tn.span.end } }
            else { ArgStep { err: 1, done: true, has: false, value: 0, row: 0 - 1, after: 0 } }
         }
      }
   }
}

// Arguments left to right. Four slots are the shape; a fifth is not (err 1).
// Written out, so an argument list costs ONE frame per nesting level.
fn collect_args(src: Region, len: Int, pos: Int, cx: Cx) -> Args {
   let a0 = push_arg(no_args(), eval_arg_at(src, len, pos, cx, true));
   if a0.done { a0 }
   else {
      let a1 = push_arg(a0, eval_arg_at(src, len, a0.after, cx, false));
      if a1.done { a1 }
      else {
         let a2 = push_arg(a1, eval_arg_at(src, len, a1.after, cx, false));
         if a2.done { a2 }
         else {
            let a3 = push_arg(a2, eval_arg_at(src, len, a2.after, cx, false));
            if a3.done { a3 }
            else { err_args(1) }
         }
      }
   }
}

// THE BOUNDARY LAW: argument `i` meets parameter `i`'s declared type at the
// declaration, both directions (Law 4). A NUMBER parameter takes the number
// an argument folded to and nothing else; a LIST parameter takes exactly a
// binding of its OWN row — the row its spelling resolves to through the one
// type walk, the very row registration made — and a crossing either way is
// the standing type refusal (err 1): a list is not one number, and a number
// is no list. A row the table does not hold is the defensive absence
// `eval_list_let_at` carries for the same reason: registration read every
// accepted signature first.
fn arg_meets(src: Region, len: Int, tb: Table, ps: Params, ac: Args, i: Int) -> Bool {
   if i >= ps.n { true }
   else {
      let ty = param_ty(ps, i);
      if !is_list_ty(src, len, ty) { arg_row(ac, i) < 0 }
      else {
         let lt = list_ty_at(src, len, ty);
         if !list_ty_ok(src, tb, lt) { false }
         else {
            let row = Table::list_index(tb, list_erow(src, tb, lt), lt.n);
            (row >= 0) && (arg_row(ac, i) == row)
         }
      }
   }
}

fn args_meet(src: Region, len: Int, tb: Table, ps: Params, ac: Args) -> Bool =
   (arg_meets(src, len, tb, ps, ac, 0) && arg_meets(src, len, tb, ps, ac, 1))
      && (arg_meets(src, len, tb, ps, ac, 2) && arg_meets(src, len, tb, ps, ac, 3))

// A call: the args in the caller's context, then the callee body with a
// fresh frame of exactly those param bindings. `pos` is just after the
// call's open paren, `cx` already one nesting deeper. The arity law carries
// ONE fact — the count — and the boundary law carries the types (Law 2).
fn eval_call_at(src: Region, len: Int, pos: Int, cx: Cx, fr: FnRef) -> EvalOut {
   let ac = collect_args(src, len, pos, cx);
   if ac.err != 0 { err_out(ac.err) }
   else if ac.n != fr.ps.n { err_out(11) }
   else if cx.call >= MAX_CALL { err_out(10) }
   else if params_dup(src, cx.tb, fr.ps) { err_out(9) }
   else if !args_meet(src, len, cx.tb, fr.ps, ac) { err_out(1) }
   else {
      let r = eval_body_at(src, len, fr.body, callee_cx(cx, build_frame(fr.ps, ac)), 0);
      if r.err != 0 { r } else { ok_out(r.value, ac.after) }
   }
}

// The record row a let's initializer spells, or -1: `NAME '{' NAME ':'`
// where NAME is a REGISTERED record. Every other plex-literal head — the
// input idiom's `Region { … }` above all — is no row of this table and
// stays the fold's err 1, exactly as it was.
fn lit_row_at(src: Region, len: Int, tb: Table, pos: Int) -> Int {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) != 1 { 0 - 1 }
   else if !region_head_at(src, len, t.span.end) { 0 - 1 }
   else {
      let k = Table::index_of(src, tb, t.span);
      if k < 0 { 0 - 1 } else if Table::row_of(tb, k).kind != 4 { 0 - 1 } else { k }
   }
}

// A record-valued binding: the literal is checked against its row HERE, at
// the binding — the declaration site is the one place a value fits, both
// directions (Law 4) — and the slot carries the row and WHERE the literal's
// field list stands, never a copy of the fields.
fn eval_rec_let_at(src: Region, len: Int, cx: Cx, nl: Int, nm: Span, pe: Int, row: Int) -> EvalOut {
   let hd = Lexer::next_token(src, len, pe);
   let pb = Expect::kind(src, len, hd.span.end, 40);
   if pb < 0 { err_out(1) }
   else {
      let r = fold_lit_at(src, len, cx.tb, Table::row_of(cx.tb, row), pb);
      if r.err != 0 { r }
      else {
         let ps = Expect::kind(src, len, r.after, 52);
         if ps < 0 { err_out(1) }
         else if dup_binding(src, cx, nm) { err_out(9) }
         else { eval_body_at(src, len, ps, with_bind_rec(cx, nm, pb, row), nl + 1) }
      }
   }
}

// A LIST-valued binding: the annotation names the row registration already
// made, the literal is judged against THAT row here — at the declaration, the
// one place a value fits, both directions (Law 4) — and the slot carries the
// row and WHERE the literal's elements stand, never a copy of them. The
// record binder's shape exactly, one axis over; what differs is only which
// roster the value is judged against, and the bound, which admits a literal
// shorter than itself and refuses one longer.
//
// A row this table does not hold is err 1: registration is what makes a list
// row, and a binder whose type names no row names no type. It is the
// defensive refusal `Table::list_insert`'s own `MAX_ROWS` arm is — every
// annotated binder of an accepted program was read by `reg_lists` first.
fn eval_list_let_at(src: Region, len: Int, cx: Cx, nl: Int, nm: Span, ty: Int, pe: Int) -> EvalOut {
   let lt = list_ty_at(src, len, ty);
   if lt.err != 0 { err_out(lt.err) }
   else if !list_ty_ok(src, cx.tb, lt) { err_out(1) }
   else {
      let row = Table::list_index(cx.tb, list_erow(src, cx.tb, lt), lt.n);
      let pb = Expect::kind(src, len, pe, 44);
      if (row < 0) || (pb < 0) { err_out(1) }
      else {
         let r = fold_list_at(src, len, cx.tb, Table::row_of(cx.tb, row), pb);
         let ps = Expect::kind(src, len, r.after, 52);
         if r.err != 0 { r }
         else if ps < 0 { err_out(1) }
         else if dup_binding(src, cx, nm) { err_out(9) }
         else { eval_body_at(src, len, ps, with_bind_rec(cx, nm, pb, row), nl + 1) }
      }
   }
}

// An annotated binder of any OTHER type: the annotation names the declared
// type and the value meets it AT the declaration, both directions (Law 4) —
// `eval_const_init`'s law, over a binding instead of a const, and no second
// spelling of it. A class that is not a NUMBER has no reader in a body — the
// class never crosses — so it is the shape refusal it already was, and so is
// a spelling no roster carries.
fn eval_ty_let_at(src: Region, len: Int, cx: Cx, nl: Int, nm: Span, ty: Int, pe: Int) -> EvalOut {
   let tw = ty_word_at(src, len, ty);
   if !Table::is_number(tw.code) { err_out(1) }
   else {
      let v = eval_expr_at(src, len, pe, ty_cx(cx, tw.code));
      if v.err != 0 { v }
      else if !Table::fit_ok(tw.code, v.value) { err_out(3) }
      else {
         let ps = Expect::kind(src, len, v.after, 52);
         if ps < 0 { err_out(1) }
         else if dup_binding(src, cx, nm) { err_out(9) }
         else { eval_body_at(src, len, ps, with_bind(cx, nm, v.value), nl + 1) }
      }
   }
}

// `('let' BINDER '=' expr ';')* expr` — lets bind in order, four at most. The
// binder is `binder_at`'s ONE walk, the very walk the grammatical skip and
// registration read, so the annotation is a position this fold reads and
// never a grammar it respells (Law 2). An ANNOTATED binder is judged against
// its declared type; an unannotated one that spells a registered record's
// literal binds a RECORD; every other initializer is one number.
fn eval_body_at(src: Region, len: Int, pos: Int, cx: Cx, nl: Int) -> EvalOut {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) != 128 {
      // A store statement is one of the input-idiom productions the SKIP
      // admits and this fold computes none of (err 1). The refusal must be
      // SPELLED: the tail expression stands on the store's own target, so a
      // fold that merely walked on would hand back a number for a body it
      // never read — a lax verdict, and lax is the one thing soundness is
      // not (Law 4).
      if store_path_at(src, len, pos) >= 0 { err_out(1) }
      else { eval_expr_at(src, len, pos, cx) }
   }
   else if nl >= MAX_LETS { err_out(14) }
   else {
      let nm = Lexer::next_token(src, len, t.span.end);
      // The MUTABLE binder needs no line of its own: a mutable local IS
      // memory and this path computes no memory, and `mut` is not the name a
      // let expects — that is this very refusal.
      if Lexer::kind_code(nm.kind) != 1 { err_out(1) }
      else {
         let b = binder_at(src, len, t.span.end);
         let pe = Expect::kind(src, len, b.after, 59);
         if pe < 0 { err_out(1) }
         else if b.ty >= 0 {
            if is_list_ty(src, len, b.ty) { eval_list_let_at(src, len, cx, nl, nm.span, b.ty, pe) }
            else { eval_ty_let_at(src, len, cx, nl, nm.span, b.ty, pe) }
         }
         else {
            let row = lit_row_at(src, len, cx.tb, pe);
            if row >= 0 { eval_rec_let_at(src, len, cx, nl, nm.span, pe, row) }
            else {
               let v = eval_expr_at(src, len, pe, cx);
               if v.err != 0 { v }
               else {
                  let ps = Expect::kind(src, len, v.after, 52);
                  if ps < 0 { err_out(1) }
                  else if dup_binding(src, cx, nm.span) { err_out(9) }
                  else { eval_body_at(src, len, ps, with_bind(cx, nm.span, v.value), nl + 1) }
               }
            }
         }
      }
   }
}

// ── the TRUTH class ───────────────────────────────────────────────────────
// `true` | `false` | the name of a Bool const — the WHOLE of a Bool const
// initializer, unchanged by the `if` vertical. The operator algebra over the
// class (`!`, `&&`, `||`, the comparisons) is a fn body's and only a fn
// body's, so an initializer that reaches for one is err 1 here; a Bool
// remains unobservable in an Int exit either way (a bare Bool name in a body
// and `(B)::Int` both refuse — the class never crosses).
//
// Its own cycle, NOT the number cycle's: a truth INITIALIZER cannot contain
// an expression and an expression cannot reach a Bool const, so the two
// never interleave. eval_tatom_at calls this fn — a cycle strictly below the
// eval cycle on the stack, entered with a fresh chain — and that is the one
// direction between them. rec<8> is the const-reference chain envelope —
// chain runs 0..8, nine activations, eight recursive calls — and the
// pigeonhole is the same one: Recognize refuses a ninth const, so a ninth
// link must revisit one (err 6).
fn rec<8> eval_truth_at(src: Region, len: Int, pos: Int, tb: Table, chain: Int) -> EvalOut {
   let t = Lexer::next_token(src, len, pos);
   let k = Lexer::kind_code(t.kind);
   if k == 140 { ok_out(1, t.span.end) }
   else if k == 141 { ok_out(0, t.span.end) }
   else if k != 1 { err_out(1) }
   else if chain >= MAX_CHAIN { err_out(6) }
   else {
      let cr = Table::lookup(src, tb, t.span);
      if cr.kind != 2 { err_out(1) }
      else if cr.code != 11 { err_out(1) }
      else {
         let r = eval_truth_at(src, len, cr.at, tb, chain + 1);
         if r.err != 0 { r } else { ok_out(r.value, t.span.end) }
      }
   }
}

// ── the TEXT class ────────────────────────────────────────────────────────
// An ASCII char literal | the name of a Char const. The literal's value is
// the ONE byte between the quotes, so `'x'` is 120.
//
// DECLARED ENVELOPE: a CharLit that is not exactly one byte in 0..=127 —
// every escape included, `'\t'` being four bytes wide — is err 1. The full
// Unicode scalar `Char` carries (Floor.ckh: size 32) is a later slice's
// work; refusing what this slice cannot fold exactly is the only lawful
// shape of that gap, because nothing truncates and nothing is lossy
// (Law 4). Its cycle and its rec<8> are eval_truth_at's, for the same
// reasons.
fn char_lit_value(src: Region, t: Token) -> Int {
   if (t.span.end - t.span.start) != 3 { 0 - 1 }
   else {
      let b = Bytes::at(src, t.span.start + 1)::Int;
      if b > 127 { 0 - 1 } else { b }
   }
}

fn rec<8> eval_text_at(src: Region, len: Int, pos: Int, tb: Table, chain: Int) -> EvalOut {
   let t = Lexer::next_token(src, len, pos);
   let k = Lexer::kind_code(t.kind);
   if k == 5 {
      let v = char_lit_value(src, t);
      if v < 0 { err_out(1) } else { ok_out(v, t.span.end) }
   }
   else if k != 1 { err_out(1) }
   else if chain >= MAX_CHAIN { err_out(6) }
   else {
      let cr = Table::lookup(src, tb, t.span);
      if cr.kind != 2 { err_out(1) }
      else if cr.code != 13 { err_out(1) }
      else {
         let r = eval_text_at(src, len, cr.at, tb, chain + 1);
         if r.err != 0 { r } else { ok_out(r.value, t.span.end) }
      }
   }
}

// ── the public surface ────────────────────────────────────────────────────

// The declared type's CODE chooses the initializer's class, and the class
// chooses its grammar. A NUMBER folds in the checked i64 word and meets its
// declared width HERE, at the declaration — never per intermediate.
fn eval_const_init(src: Region, len: Int, pos: Int, tb: Table, ty: Int) -> EvalOut {
   if ty == 11 { eval_truth_at(src, len, pos, tb, 0) }
   else if ty == 13 { eval_text_at(src, len, pos, tb, 0) }
   else if !Table::is_number(ty) { err_out(1) }
   else {
      let r = eval_expr_at(src, len, pos, top_cx(tb, ty, false));
      if r.err != 0 { r }
      else if !Table::fit_ok(ty, r.value) { err_out(3) }
      else { r }
   }
}

fn eval_fn_body(src: Region, len: Int, pos: Int, tb: Table) -> EvalOut =
   eval_body_at(src, len, pos, top_cx(tb, 1, true), 0)

// A fn body folded from OUTSIDE the cycle, under a frame the caller built
// and at the caller's own call depth: the emitter folds a call it decided
// to fold, and the verdict must be the one an in-eval call reaches — the
// same body, the same bindings, the same envelopes (Law 2: one meaning).
// A callee body is a NEW expression — paren depth 0, a fresh const chain,
// the declared Int return — which is exactly `callee_cx`'s law, stated here
// against the caller's `call` rather than derived from a caller context.
fn eval_called_body(src: Region, len: Int, body: Int, tb: Table, fr: Slots, call: Int) -> EvalOut =
   eval_body_at(src, len, body,
      Cx { tb: tb, ty: 1, in_fn: true, chain: 0, call: call, pd: 0, fr: fr }, 0)

// A TRUTH expression at a fresh const chain — the class's whole entry.
fn eval_truth(src: Region, len: Int, pos: Int, tb: Table) -> EvalOut =
   eval_truth_at(src, len, pos, tb, 0)

// ── tests — the machine's word (Law 3) ────────────────────────────────────
// Byte offsets are computed, never counted: the prefix through a
// construct's start IS its position, so `Bytes::str_len` of that prefix is
// the offset the cell passes in. The programs are spelled without optional
// spacing — a string literal of the bootstrap stays inside its size class.

// A bare expression or body declares nothing, so its table is the seeded
// one — every scalar leaf and no declaration.
fn eval_ty_str(s: String, ty: Int) -> EvalOut =
   eval_const_init(Bytes::of_str(s), Bytes::str_len(s), 0, Table::empty_table(), ty)

fn eval_str(s: String) -> EvalOut = eval_ty_str(s, 1)

fn body_str(s: String) -> EvalOut =
   eval_fn_body(Bytes::of_str(s), Bytes::str_len(s), 0, Table::empty_table())

// A body an `else if` chain outgrows the bare `String<64>` with: the same
// rep-word read Recognize's `recognize_str` makes, at the wider size class.
fn body_str256(s: String<256>) -> EvalOut =
   eval_fn_body(Region { offset: s.value.position, size: s.value.len }, s.value.len::Int,
      0, Table::empty_table())

fn skip_str256(s: String<256>) -> Int =
   skip_expr(Region { offset: s.value.position, size: s.value.len }, s.value.len::Int, 0)

fn skip_body256(s: String<256>) -> Int =
   skip_body(Region { offset: s.value.position, size: s.value.len }, s.value.len::Int, 0)

// A whole program: its declarations register once, then the body at `pos` —
// the length of `head` — folds against the table. A registration refusal is
// the fold's verdict, so a cell can never read a value past one.
fn prog_at(prog: String, pos: Int, ty: Int, in_fn: Bool) -> EvalOut {
   let src = Bytes::of_str(prog);
   let n = Bytes::str_len(prog);
   let r = register(src, n, Bytes::str_len("mod Main"::String));
   if r.err != 0 { err_out(r.err) }
   else if in_fn { eval_fn_body(src, n, pos, r.tb) }
   else { eval_const_init(src, n, pos, r.tb, ty) }
}

fn prog_out(prog: String, head: String) -> EvalOut =
   prog_at(prog, Bytes::str_len(head), 1, true)

// One const's initializer inside a whole program: `head` is the prefix
// through that const's `=`, so its length IS the initializer's position.
fn const_out(prog: String, head: String, ty: Int) -> EvalOut =
   prog_at(prog, Bytes::str_len(head), ty, false)

// The type code one ascription word spells — the registry's own roster,
// asked here as context for the value laws below. The roster's OWN cell is
// Table.ck's `the_scalar_roster_names_every_spelling_and_nothing_else`.
fn code_of(s: String) -> Int =
   Table::scalar_code(Bytes::of_str(s), Lexer::next_token(Bytes::of_str(s), Bytes::str_len(s), 0))

test fn addition_holds_its_boundary_both_directions() -> Unit {
   let lo = eval_str("9223372036854775807 + 0"::String);
   let hi = eval_str("9223372036854775807 + 1"::String);
   Assert::check(lo.err == 0 && lo.value == Table::MAX_INT, "MAX + 0 is exactly MAX");
   Assert::check(hi.err == 5, "MAX + 1 leaves the word");
}

test fn subtraction_holds_its_boundary_both_directions() -> Unit {
   let lo = eval_str("((0 - 9223372036854775807) - 1) - 0"::String);
   let hi = eval_str("((0 - 9223372036854775807) - 1) - 1"::String);
   Assert::check(lo.err == 0 && lo.value == Table::MIN_INT, "MIN - 0 is exactly MIN");
   Assert::check(hi.err == 5, "MIN - 1 leaves the word");
}

test fn multiplication_holds_all_four_sign_quadrants() -> Unit {
   let pp_ok = eval_str("3037000499 * 3037000499"::String);
   let pp_no = eval_str("3037000500 * 3037000500"::String);
   let np_ok = eval_str("(0 - 4611686018427387904) * 2"::String);
   let np_no = eval_str("(0 - 4611686018427387905) * 2"::String);
   Assert::check(pp_ok.err == 0, "the largest square inside the word is inside it");
   Assert::check(pp_no.err == 5, "one more leaves the word");
   Assert::check(np_ok.err == 0 && np_ok.value == Table::MIN_INT, "MIN is reachable by a product");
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
   Assert::check(ok.err == 0 && ok.value == Table::MAX_INT, "the 19-digit maximum folds");
   Assert::check(over.err == 5, "one more leaves the word during the fold");
}

test fn twenty_digits_never_fit_and_a_non_digit_is_not_the_shape() -> Unit {
   let wide = eval_str("12345678901234567890"::String);
   let hex = eval_str("0x2a"::String);
   Assert::check(wide.err == 5, "every 20-digit decimal exceeds the word");
   Assert::check(hex.err == 1, "an int literal is decimal digits only");
}

// The law this cell pins REPLACED the per-intermediate u8 law: the probe
// `const X: u8 = (200 + 100) - 250;` is ACCEPTED with 50 by the bootstrap,
// and `const X: i8 = 130;` is REFUSED — the declared width is met by the
// VALUE, at the DECLARATION, and the intermediates are numbers of the fold
// word.
test fn a_declared_width_is_met_by_the_value_not_by_the_intermediates() -> Unit {
   let hi = eval_ty_str("255"::String, 5);
   let over = eval_ty_str("256"::String, 5);
   let mid = eval_ty_str("(200 + 100) - 250"::String, 5);
   let big = eval_ty_str("100 * 3"::String, 5);
   let neg = eval_ty_str("2 - 5"::String, 5);
   Assert::check(hi.err == 0 && hi.value == 255, "255 is the u8 ceiling");
   Assert::check(over.err == 3, "256 is outside the declared u8");
   Assert::check(mid.err == 0 && mid.value == 50, "an intermediate of 300 folds: only the value meets the width");
   Assert::check(big.err == 3, "a VALUE of 300 does not fit the declared u8");
   Assert::check(neg.err == 3, "a negative value does not fit it either");
}

test fn the_signed_widths_hold_both_of_their_boundaries() -> Unit {
   let i8_lo = eval_ty_str("0 - 128"::String, 2);
   let i8_under = eval_ty_str("0 - 129"::String, 2);
   let i8_hi = eval_ty_str("127"::String, 2);
   let i8_over = eval_ty_str("128"::String, 2);
   Assert::check(i8_lo.err == 0 && i8_lo.value == (0 - 128), "-128 is i8's floor (size 8, signed)");
   Assert::check(i8_under.err == 3, "-129 is under it");
   Assert::check(i8_hi.err == 0 && i8_hi.value == 127, "127 is i8's ceiling");
   Assert::check(i8_over.err == 3, "128 is over it (probe: const X: i8 = 130 refuses)");
}

test fn i16_and_i32_hold_their_boundaries_both_directions() -> Unit {
   let a = eval_ty_str("0 - 32768"::String, 3);
   let b = eval_ty_str("0 - 32769"::String, 3);
   let c = eval_ty_str("32767"::String, 3);
   let d = eval_ty_str("32768"::String, 3);
   let e = eval_ty_str("2147483647"::String, 4);
   let f = eval_ty_str("2147483648"::String, 4);
   let g = eval_ty_str("0 - 2147483648"::String, 4);
   let h = eval_ty_str("0 - 2147483649"::String, 4);
   Assert::check(a.err == 0 && b.err == 3, "i16's floor is -2^15, one under is outside");
   Assert::check(c.err == 0 && d.err == 3, "i16's ceiling is 2^15-1, one over is outside");
   Assert::check(e.err == 0 && f.err == 3, "i32's ceiling is 2^31-1, one over is outside");
   Assert::check(g.err == 0 && h.err == 3, "i32's floor is -2^31, one under is outside");
}

test fn the_unsigned_widths_hold_their_ceilings_and_their_shared_floor() -> Unit {
   let u16_hi = eval_ty_str("65535"::String, 6);
   let u16_over = eval_ty_str("65536"::String, 6);
   let u32_hi = eval_ty_str("4294967295"::String, 7);
   let u32_over = eval_ty_str("4294967296"::String, 7);
   let byte_hi = eval_ty_str("255"::String, 9);
   let byte_over = eval_ty_str("256"::String, 9);
   let u16_neg = eval_ty_str("0 - 1"::String, 6);
   Assert::check(u16_hi.err == 0 && u16_over.err == 3, "u16's ceiling is 2^16-1");
   Assert::check(u32_hi.err == 0 && u32_over.err == 3, "u32's ceiling is 2^32-1");
   Assert::check(byte_hi.err == 0 && byte_over.err == 3, "byte carries u8's numbers under its own name");
   Assert::check(u16_neg.err == 3, "0 is every unsigned leaf's floor");
}

test fn bit_is_a_number_of_exactly_two_values() -> Unit {
   let zero = eval_ty_str("0"::String, 12);
   let one = eval_ty_str("1"::String, 12);
   let two = eval_ty_str("2"::String, 12);
   let truth = eval_ty_str("true"::String, 12);
   Assert::check(zero.err == 0 && zero.value == 0, "0 is a bit");
   Assert::check(one.err == 0 && one.value == 1, "1 is a bit (size 1, unsigned)");
   Assert::check(two.err == 3, "2 is outside the one-bit width");
   Assert::check(truth.err == 1, "a bit is a NUMBER: `true` is the other class");
}

test fn u64_is_struck_until_the_word_can_spell_it() -> Unit {
   Assert::check(code_of("u64"::String) == (0 - 1), "u64 is off the roster: the fold word spells half of it, and half a type is under-cover (Law 4)");
   let over = eval_ty_str("9223372036854775808"::String, 1);
   Assert::check(over.err == 5, "past the word is err 5 under any roster code");
}

test fn the_int_word_holds_both_of_its_own_boundaries() -> Unit {
   let lo = eval_ty_str("(0 - 9223372036854775807) - 1"::String, 1);
   let hi = eval_ty_str("9223372036854775807"::String, 1);
   Assert::check(lo.err == 0 && lo.value == Table::MIN_INT, "i64's floor is -2^63");
   Assert::check(hi.err == 0 && hi.value == Table::MAX_INT, "i64's ceiling is 2^63-1");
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

test fn a_const_chain_folds_through_the_registry() -> Unit {
   let prog = "mod Main\nconst A:Int=2;\nconst B:Int=A*3;\nfn m()->Int{B+1}"::String;
   let head = "mod Main\nconst A:Int=2;\nconst B:Int=A*3;\nfn m()->Int{"::String;
   let o = prog_out(prog, head);
   Assert::check(o.err == 0, "the chain resolves link by link, each link one row");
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

// A const initializer names ACROSS the NUMBER class and the DECLARING site
// is where the width is met (probe: `const A: Int = 4; const B: u8 = A;`
// gives 4, and the same pair with A = 300 refuses at B).
test fn a_number_const_names_any_other_number_const() -> Unit {
   let fit = "mod Main\nconst A:Int=4;\nconst B:u8=A;"::String;
   let fith = "mod Main\nconst A:Int=4;\nconst B:u8="::String;
   let unfit = "mod Main\nconst A:Int=300;\nconst B:u8=A;"::String;
   let unfith = "mod Main\nconst A:Int=300;\nconst B:u8="::String;
   let up = "mod Main\nconst A:u8=42;\nconst B:i16=A;"::String;
   let uph = "mod Main\nconst A:u8=42;\nconst B:i16="::String;
   let a = const_out(fit, fith, 5);
   Assert::check(a.err == 0 && a.value == 4, "an Int const reaches a u8 declaration that fits it");
   Assert::check(const_out(unfit, unfith, 5).err == 3, "300 does not fit the DECLARING site's u8");
   let b = const_out(up, uph, 3);
   Assert::check(b.err == 0 && b.value == 42, "a u8 const reaches an i16 declaration");
}

test fn mixed_width_operands_fold_in_the_one_word() -> Unit {
   let prog = "mod Main\nconst A:i16=300;\nconst B:u8=7;\nconst C:i16=A+B;"::String;
   let head = "mod Main\nconst A:i16=300;\nconst B:u8=7;\nconst C:i16="::String;
   let o = const_out(prog, head, 3);
   Assert::check(o.err == 0, "an i16 and a u8 are both numbers of the fold word");
   Assert::check(o.value == 307, "the sum meets the declaring site's i16");
}

// `Int` IS `i64` and `Size` IS `u16` (stdlib Types.ck): the alias is a
// spelling, never a second type (Law 2).
test fn the_transparent_aliases_are_the_same_type_both_spellings() -> Unit {
   let fit = "mod Main\nconst A:Size=65535;\nconst B:Int=A;"::String;
   let fith = "mod Main\nconst A:Size=65535;\nconst B:Int="::String;
   let unfit = "mod Main\nconst A:Size=65536;\nconst B:Int=A;"::String;
   let unfith = "mod Main\nconst A:Size=65536;\nconst B:Int="::String;
   let o = const_out(fit, fith, 1);
   Assert::check(code_of("Size"::String) == code_of("u16"::String), "Size and u16 are one code");
   Assert::check(code_of("Int"::String) == code_of("i64"::String), "Int and i64 are one code");
   Assert::check(o.err == 0 && o.value == 65535, "a Size const carries u16's ceiling");
   Assert::check(const_out(unfit, unfith, 1).err == 3, "and u16's refusal one past it");
}

test fn the_widening_form_pairs_with_a_narrow_declaration_exactly() -> Unit {
   let up = "mod Main\nconst E:u8=250+5;\nfn m()->Int{(E)::Int}"::String;
   let uph = "mod Main\nconst E:u8=250+5;\nfn m()->Int{"::String;
   let bad = "mod Main\nconst C:Int=42;\nfn m()->Int{(C)::Int}"::String;
   let badh = "mod Main\nconst C:Int=42;\nfn m()->Int{"::String;
   let a = prog_out(up, uph);
   Assert::check(a.err == 0 && a.value == 255, "the initializer folds and meets its u8");
   Assert::check(prog_out(bad, badh).err == 1, "an Int const is already the exit width");
}

test fn the_widening_carries_the_declared_width_of_what_it_names() -> Unit {
   let prog = "mod Main\nconst E:u8=250+6;\nfn m()->Int{(E)::Int}"::String;
   let head = "mod Main\nconst E:u8=250+6;\nfn m()->Int{"::String;
   Assert::check(prog_out(prog, head).err == 3, "256 is outside E's declared u8, named or not");
}

test fn the_widening_takes_every_narrow_number_const() -> Unit {
   let s16 = "mod Main\nconst A:i16=300;\nfn m()->Int{(A)::Int}"::String;
   let s16h = "mod Main\nconst A:i16=300;\nfn m()->Int{"::String;
   let sby = "mod Main\nconst A:byte=255;\nfn m()->Int{(A)::Int}"::String;
   let sbyh = "mod Main\nconst A:byte=255;\nfn m()->Int{"::String;
   Assert::check(prog_out(s16, s16h).value == 300, "an i16 const widens");
   Assert::check(prog_out(sby, sbyh).value == 255, "a byte const widens");
}

test fn a_trailing_comma_is_the_skips_superset_not_the_shape() -> Unit {
   let good = "mod Main\nfn f(a:Int)->Int{a}\nfn m()->Int{f(7)}"::String;
   let goodh = "mod Main\nfn f(a:Int)->Int{a}\nfn m()->Int{"::String;
   let bad = "mod Main\nfn f(a:Int)->Int{a}\nfn m()->Int{f(7,)}"::String;
   let badh = "mod Main\nfn f(a:Int)->Int{a}\nfn m()->Int{"::String;
   Assert::check(prog_out(good, goodh).value == 7, "the declared list folds");
   Assert::check(prog_out(bad, badh).err == 1, "`f(7,)` is not the declared grammar — eval decides, err 1");
}

// The three types the Int exit cannot render: two by their class, and
// `bit` — a NUMBER in the value world — by the same probe, the bootstrap's
// E0722 on `(A)::Int` for a `bit` const.
test fn the_widening_refuses_what_the_int_exit_cannot_render() -> Unit {
   let b = "mod Main\nconst A:Bool=true;\nfn m()->Int{(A)::Int}"::String;
   let bh = "mod Main\nconst A:Bool=true;\nfn m()->Int{"::String;
   let c = "mod Main\nconst A:Char='x';\nfn m()->Int{(A)::Int}"::String;
   let ch = "mod Main\nconst A:Char='x';\nfn m()->Int{"::String;
   let o = "mod Main\nconst A:bit=1;\nfn m()->Int{(A)::Int}"::String;
   let oh = "mod Main\nconst A:bit=1;\nfn m()->Int{"::String;
   Assert::check(prog_out(b, bh).err == 1, "a Bool does not widen to Int");
   Assert::check(prog_out(c, ch).err == 1, "a Char does not widen to Int");
   Assert::check(prog_out(o, oh).err == 1, "a bit does not widen to Int either");
}

test fn a_bare_narrow_const_needs_the_widening_in_a_body() -> Unit {
   let u = "mod Main\nconst E:u8=42;\nfn m()->Int{E}"::String;
   let uh = "mod Main\nconst E:u8=42;\nfn m()->Int{"::String;
   let s = "mod Main\nconst E:i16=42;\nfn m()->Int{E}"::String;
   let sh = "mod Main\nconst E:i16=42;\nfn m()->Int{"::String;
   Assert::check(prog_out(u, uh).err == 1, "a bare u8 name is not an Int-context value");
   Assert::check(prog_out(s, sh).err == 1, "a bare i16 name is not one either");
}

test fn the_truth_class_folds_its_two_literals_and_its_own_names() -> Unit {
   let t = eval_ty_str("true"::String, 11);
   let f = eval_ty_str("false"::String, 11);
   let n = eval_ty_str("1"::String, 11);
   let prog = "mod Main\nconst A:Bool=true;\nconst B:Bool=A;"::String;
   let head = "mod Main\nconst A:Bool=true;\nconst B:Bool="::String;
   let chain = const_out(prog, head, 11);
   Assert::check(t.err == 0 && t.value == 1, "true is the TRUTH class's one literal");
   Assert::check(f.err == 0 && f.value == 0, "false is its other");
   Assert::check(n.err == 1, "a number is not a Bool initializer");
   Assert::check(chain.err == 0 && chain.value == 1, "a Bool const names another Bool const");
}

test fn a_truth_never_reaches_a_number_declaration() -> Unit {
   let prog = "mod Main\nconst B:Bool=true;\nconst C:u8=B;"::String;
   let head = "mod Main\nconst B:Bool=true;\nconst C:u8="::String;
   Assert::check(const_out(prog, head, 5).err == 1, "a Bool name is not a NUMBER initializer's value");
}

test fn the_text_class_folds_one_ascii_byte_and_its_own_names() -> Unit {
   let x = eval_ty_str("'x'"::String, 13);
   let two = eval_ty_str("'ab'"::String, 13);
   let esc = eval_ty_str("'\\t'"::String, 13);
   let num = eval_ty_str("65"::String, 13);
   let prog = "mod Main\nconst A:Char='x';\nconst B:Char=A;"::String;
   let head = "mod Main\nconst A:Char='x';\nconst B:Char="::String;
   let chain = const_out(prog, head, 13);
   Assert::check(x.err == 0 && x.value == 120, "'x' is the one byte 120");
   Assert::check(two.err == 1, "two bytes between the quotes is not one char");
   Assert::check(esc.err == 1, "an escape is outside this slice's declared envelope");
   Assert::check(num.err == 1, "a number is not a Char initializer");
   Assert::check(chain.err == 0 && chain.value == 120, "a Char const names another Char const");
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
   let e = eval_const_init(src, n, 0, Table::empty_table(), 1);
   Assert::check(e.err == 0 && e.value == 7, "one op per level: 1 + (2 * 3)");
   Assert::check(skip_expr(src, n, 0) == e.after, "the skip lands where the eval landed");
}

test fn a_same_precedence_chain_simply_stops() -> Unit {
   let s = "1 + 2 + 3"::String;
   let src = Bytes::of_str(s);
   let o = eval_const_init(src, Bytes::str_len(s), 0, Table::empty_table(), 1);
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

// The skip is a declared SUPERSET: it takes the TRUTH and TEXT atoms
// wherever an atom stands, so ONE `skip_expr` walks a const declaration of
// any class for Recognize, and eval — which knows the declared class — is
// what refuses the crossing.
test fn the_skip_takes_every_class_of_initializer_atom() -> Unit {
   let t = "true"::String;
   let f = "false"::String;
   let c = "'x'"::String;
   Assert::check(skip_expr(Bytes::of_str(t), Bytes::str_len(t), 0) == 4, "the skip walks `true`");
   Assert::check(skip_expr(Bytes::of_str(f), Bytes::str_len(f), 0) == 5, "the skip walks `false`");
   Assert::check(skip_expr(Bytes::of_str(c), Bytes::str_len(c), 0) == 3, "the skip walks a char literal");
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

// ── the choice: comparisons, the truth algebra, the `if` atom ─────────────

test fn the_ordering_comparisons_fold_and_choose_a_branch() -> Unit {
   let lt = body_str("if 1<2{42}else{7}"::String);
   let lt_n = body_str("if 2<1{7}else{42}"::String);
   let le = body_str("if 2<=2{42}else{7}"::String);
   let le_n = body_str("if 3<=2{7}else{42}"::String);
   let gt = body_str("if 2>1{42}else{7}"::String);
   let gt_n = body_str("if 1>2{7}else{42}"::String);
   let ge = body_str("if 2>=2{42}else{7}"::String);
   let ge_n = body_str("if 1>=2{7}else{42}"::String);
   Assert::check(lt.value == 42 && lt_n.value == 42, "`<` names one branch and then the other");
   Assert::check(le.value == 42 && le_n.value == 42, "`<=` holds its own boundary and one past it");
   Assert::check(gt.value == 42 && gt_n.value == 42, "`>` names one branch and then the other");
   Assert::check(ge.value == 42 && ge_n.value == 42, "`>=` holds its own boundary and one past it");
   Assert::check(lt.err == 0 && ge_n.err == 0, "a comparison is a condition, never an error");
}

test fn the_equality_comparisons_fold_and_choose_a_branch() -> Unit {
   let eq = body_str("if 2==2{42}else{7}"::String);
   let eq_n = body_str("if 2==3{7}else{42}"::String);
   let ne = body_str("if 2!=3{42}else{7}"::String);
   let ne_n = body_str("if 2!=2{7}else{42}"::String);
   Assert::check(eq.err == 0 && eq.value == 42, "`==` holds on equal operands");
   Assert::check(eq_n.value == 42, "and names the else on unequal ones");
   Assert::check(ne.err == 0 && ne.value == 42, "`!=` holds on unequal operands");
   Assert::check(ne_n.value == 42, "and names the else on equal ones");
}

test fn an_if_over_a_bool_const_picks_the_exit() -> Unit {
   let t = "mod Main\nconst A:Bool=true;\nfn m()->Int{if A{42}else{7}}"::String;
   let th = "mod Main\nconst A:Bool=true;\nfn m()->Int{"::String;
   let f = "mod Main\nconst A:Bool=false;\nfn m()->Int{if A{7}else{42}}"::String;
   let fh = "mod Main\nconst A:Bool=false;\nfn m()->Int{"::String;
   Assert::check(prog_out(t, th).value == 42, "a true Bool const names the then-branch");
   Assert::check(prog_out(f, fh).value == 42, "a false one names the else");
}

test fn an_else_if_chain_selects_the_arm_its_condition_names() -> Unit {
   let first = body_str("if 1<2{42}else if 1<2{7}else{9}"::String);
   let middle = body_str("if 2<1{7}else if 1<2{42}else{9}"::String);
   let last = body_str("if 2<1{7}else if 3<2{9}else{42}"::String);
   Assert::check(first.err == 0 && first.value == 42, "the first arm whose condition holds is the value");
   Assert::check(middle.value == 42, "a middle arm is selected the same way");
   Assert::check(last.value == 42, "the final else is the arm no condition named");
}

test fn the_truth_algebra_folds_over_its_atoms() -> Unit {
   let both = body_str("if (true&&false)||true{42}else{7}"::String);
   let neg = body_str("if !false{42}else{7}"::String);
   let negc = body_str("if !(1>2){42}else{7}"::String);
   let prog = "mod Main\nconst A:Bool=false;\nfn m()->Int{if !A{42}else{7}}"::String;
   let head = "mod Main\nconst A:Bool=false;\nfn m()->Int{"::String;
   Assert::check(both.err == 0 && both.value == 42, "`&&` settles false and `||` takes the second operand");
   Assert::check(neg.value == 42, "`!` inverts a truth literal");
   Assert::check(negc.value == 42, "`!` inverts a parenthesised comparison");
   Assert::check(prog_out(prog, head).value == 42, "`!` inverts a Bool const");
}

// The three probe spellings of the short-circuit law: a settled operand and
// an unselected branch are walked for shape and never folded, so the `1 / 0`
// in each is a division nobody performed.
test fn a_settled_side_is_judged_by_shape_and_never_folded() -> Unit {
   let disj = body_str("if true||(1/0<2){42}else{7}"::String);
   let conj = body_str("if false&&(1/0<2){7}else{42}"::String);
   let branch = body_str("if 1<2{42}else{1/0}"::String);
   Assert::check(disj.err == 0 && disj.value == 42, "`||` never folds the operand its first settles");
   Assert::check(conj.err == 0 && conj.value == 42, "`&&` never folds it either");
   Assert::check(branch.err == 0 && branch.value == 42, "the unselected branch is never folded");
}

test fn the_selected_side_of_every_choice_still_folds() -> Unit {
   let branch = body_str("if 1>2{42}else{1/0}"::String);
   let lhs = body_str("if (1/0<2)||true{42}else{7}"::String);
   Assert::check(branch.err == 4, "the SELECTED branch names the divisor law");
   Assert::check(lhs.err == 4, "the left operand of `||` folds whatever follows it");
}

test fn a_dead_branch_is_a_shape_and_the_skips_superset_takes_it() -> Unit {
   let truthy = body_str("if 1<2{42}else{true}"::String);
   let broken = body_str("if 1<2{42}else{1+}"::String);
   Assert::check(truthy.err == 0 && truthy.value == 42,
      "a dead `{ true }` is the skip's declared superset — the class is never read");
   Assert::check(broken.err == 1, "a dead branch with no shape is still refused");
}

test fn a_condition_is_a_truth_and_an_if_is_a_fn_bodys() -> Unit {
   let num = body_str("if 1{42}else{7}"::String);
   let init = eval_str("if 1<2{4}else{5}"::String);
   Assert::check(num.err == 1, "a number is not a condition: the class never crosses");
   Assert::check(init.err == 1, "an `if` is a fn body's shape, never a const initializer's");
}

test fn a_truth_chain_stops_exactly_as_every_other_chain_does() -> Unit {
   let cmp = body_str("if 1<2<3{42}else{7}"::String);
   let conj = body_str("if true&&true&&true{42}else{7}"::String);
   let disj = body_str("if true||true||true{42}else{7}"::String);
   let bang = body_str("if !!true{42}else{7}"::String);
   Assert::check(cmp.err == 1, "a comparison does not chain");
   Assert::check(conj.err == 1, "`&&` does not chain");
   Assert::check(disj.err == 1, "`||` does not chain");
   Assert::check(bang.err == 1, "one `!` per truth atom: `!(!x)` spells the nesting");
}

// Each `else if` arm is one nesting, so the paren-depth number bounds the
// chain: the head takes depth 1 and the eighth arm takes depth 8.
test fn the_else_if_chain_envelope_is_exact_at_eight_arms() -> Unit {
   let at8 = "if 1>2{0}else if 1>2{0}else if 1>2{0}else if 1>2{0}else if 1>2{0}else if 1>2{0}else if 1>2{0}else if 1>2{0}else {42}"::String<256>;
   let at9 = "if 1>2{0}else if 1>2{0}else if 1>2{0}else if 1>2{0}else if 1>2{0}else if 1>2{0}else if 1>2{0}else if 1>2{0}else if 1>2{0}else {42}"::String<256>;
   let ok = body_str256(at8);
   let over = body_str256(at9);
   Assert::check(ok.err == 0 && ok.value == 42, "eight arms are the envelope");
   Assert::check(over.err == 8, "a ninth arm names the nesting law");
   Assert::check(skip_str256(at8) == ok.after, "the skip walks the eighth arm to the eval's own landing");
   Assert::check(skip_str256(at9) == (0 - 2), "and refuses the ninth at exactly the same boundary");
}

// The dead-side law made observable: the skip measures the dead side's OWN
// envelope from depth 0, exactly as it measures an uncalled fn body — so a
// dead side 8 deep is accepted even where the LIVE walk already stands 5
// deep, and a 9th dead nesting is still err 8. Both dead positions carry
// the same law: a skipped branch and a skipped operand.
test fn a_dead_side_measures_its_own_envelope_both_directions() -> Unit {
   let deep_ctx = body_str("(((((if 1<2{42}else{((((((((7))))))))})))))"::String);
   let over = body_str("if 1<2{42}else{(((((((((7)))))))))}"::String);
   let operand = body_str("if true||((((((((true)))))))){42}else{7}"::String);
   let operand_over = body_str("if true||(((((((((true))))))))){42}else{7}"::String);
   Assert::check(deep_ctx.err == 0 && deep_ctx.value == 42, "a dead branch 8 deep inside a live context 5 deep is the fresh envelope");
   Assert::check(over.err == 8, "a 9th dead nesting still names the nesting law");
   Assert::check(operand.err == 0 && operand.value == 42, "a settled || skips a dead operand 8 deep");
   Assert::check(operand_over.err == 8, "and its 9th is the same refusal");
}

test fn an_if_is_an_atom_of_the_number_grammar() -> Unit {
   let paren = body_str("(if 1<2{40}else{5})+2"::String);
   let bound = body_str("let x=if 1<2{40}else{5};x+2"::String);
   Assert::check(paren.err == 0 && paren.value == 42, "a parenthesised `if` is an operand");
   Assert::check(bound.err == 0 && bound.value == 42, "a `let` binds an `if`'s value");
}

test fn the_skip_agrees_with_the_eval_on_where_an_if_ends() -> Unit {
   let s = "if 1<2{42}else{7}"::String;
   let src = Bytes::of_str(s);
   let n = Bytes::str_len(s);
   let e = eval_fn_body(src, n, 0, Table::empty_table());
   Assert::check(e.err == 0 && e.value == 42, "the if folds to its then-branch");
   Assert::check(skip_expr(src, n, 0) == e.after, "the skip lands where the eval landed");
   Assert::check(skip_body(src, n, 0) == e.after, "the body skip walks an if tail too");
}

// ── the input idiom: the skip's four new productions ──────────────────────
// Each cell states the SUPERSET from both sides — the skip walks the whole
// spelling, and the fold refuses it with err 1 — because a superset nobody
// measured from both directions is a claim, not a law (Law 4).

test fn the_skip_walks_a_qualified_call_wherever_an_atom_stands() -> Unit {
   let carve = "Floor::mmap((K)::usize)"::String<256>;
   let read = "Floor::read_bytes(0,buf,LEN)"::String<256>;
   let byte = "Bytes::at(buf,0)"::String<256>;
   Assert::check(skip_str256(carve) == carve.value.len::Int, "a qualified call with an ascribed argument is one atom");
   Assert::check(skip_str256(read) == read.value.len::Int, "three arguments walk as a call's do");
   Assert::check(skip_str256(byte) == byte.value.len::Int, "so does a two-argument one");
}

test fn the_fold_refuses_a_qualified_call_as_a_value() -> Unit {
   let carve = body_str256("Floor::mmap((K)::usize)"::String<256>);
   let byte = body_str256("Bytes::at(buf,0)"::String<256>);
   Assert::check(carve.err == 1, "a carve is a runtime construct, never a number this fold computes");
   Assert::check(byte.err == 1, "neither is an input byte");
}

// The head of a qualified call is an ordinary NAME, so a DECLARED name in
// that position must refuse too: the `::` is what decides, never the
// spelling that precedes it.
test fn a_declared_name_does_not_become_a_qualified_call() -> Unit {
   let prog = "mod Main\nconst A:Int=1;\nfn m()->Int{A::at(0)}"::String;
   let head = "mod Main\nconst A:Int=1;\nfn m()->Int{"::String;
   Assert::check(prog_out(prog, head).err == 1, "a const's name under a `::` is still the qualified call the fold refuses");
}

test fn the_ascription_atom_takes_both_words_and_both_inners() -> Unit {
   let name_usize = "(K)::usize"::String<256>;
   let call_int = "(Bytes::at(buf,0))::Int"::String<256>;
   let call_usize = "(Bytes::at(buf,0))::usize"::String<256>;
   Assert::check(skip_str256(name_usize) == name_usize.value.len::Int, "`usize` is the ascription's other word");
   Assert::check(skip_str256(call_int) == call_int.value.len::Int, "a qualified call is the ascription's other inner");
   Assert::check(skip_str256(call_usize) == call_usize.value.len::Int, "and the two grow independently");
}

test fn the_fold_computes_only_the_narrow_const_widening() -> Unit {
   let narrow = "mod Main\nconst E:u8=42;\nfn m()->Int{(E)::Int}"::String;
   let narrowh = "mod Main\nconst E:u8=42;\nfn m()->Int{"::String;
   let wide = "mod Main\nconst E:u8=42;\nfn m()->Int{(E)::usize}"::String;
   let wideh = "mod Main\nconst E:u8=42;\nfn m()->Int{"::String;
   let call = body_str256("(Bytes::at(buf,0))::Int"::String<256>);
   Assert::check(prog_out(narrow, narrowh).value == 42, "`(NAME)::Int` is the one member this fold computes");
   Assert::check(prog_out(wide, wideh).err == 1, "the same const under `usize` is the Floor's width, not the exit's");
   Assert::check(call.err == 1, "a qualified call inside the ascription is refused with the call itself");
}

// A name followed by `{` is also where a condition stands, so the plex
// literal is told apart by `'{' NAME ':'` and nothing else.
test fn the_skip_walks_a_plex_literal_and_still_walks_a_bare_condition() -> Unit {
   let plex = "Region{offset:base,size:(K)::usize}"::String<256>;
   let cond = "if flag{42}else{7}"::String<256>;
   Assert::check(skip_str256(plex) == plex.value.len::Int, "two fields and their atoms are one plex literal");
   Assert::check(skip_str256(cond) == cond.value.len::Int, "a bare name before a brace is still a condition");
}

test fn the_fold_refuses_a_plex_literal_as_a_value() -> Unit {
   let o = body_str256("Region{offset:1,size:2}"::String<256>);
   Assert::check(o.err == 1, "a plex over the carve is no number this fold computes");
}

// The whole idiom as one body: three lets, the release statement, the tail.
test fn the_body_skip_walks_the_whole_input_idiom() -> Unit {
   let b = "let base=Floor::mmap((K)::usize);let buf=Region{offset:base,size:(K)::usize};let n=Floor::read_bytes(0,buf,K);Floor::munmap(base,(K)::usize);n"::String<256>;
   Assert::check(skip_body256(b) == b.value.len::Int, "the carve, the plex, the read, the release and the tail are one body's shape");
   Assert::check(body_str256(b).err == 1, "and not one number of them folds");
}

// The release stands in exactly ONE position: after every let, before the
// tail. Both neighbours of that position are the shape refusal the walk
// already carried.
test fn the_release_statement_stands_once_and_only_before_the_tail() -> Unit {
   let before = "Floor::f(1);let a=1;a"::String;
   let twice = "let a=1;Floor::f(a);Floor::g(a);a"::String;
   let head = "let a=1;Floor::f(a);Floor::g(a)"::String;
   Assert::check(skip_body(Bytes::of_str(before), Bytes::str_len(before), 0) == (0 - 1),
      "a statement before the lets leaves the `let` where an atom was expected");
   Assert::check(skip_body(Bytes::of_str(twice), Bytes::str_len(twice), 0) == Bytes::str_len(head),
      "a second statement is the tail expression, and its `;` is left for the caller to refuse");
}

// LOOKUP IDENTITY. The row a name resolves to IS the declaration standing at
// that name's own position: the table INDEXES the source, it never copies
// it, so `at` is a position this cell computes from the prefix and the value
// read through the row is the value read at the declaration. Both
// directions: before registration `A` has no row, a PARAMETER never has one
// (a frame binding is not a declaration), and the seeded `Int` row answers
// out of the very same table.
test fn a_name_resolves_to_the_row_its_own_declaration_registered() -> Unit {
   let p = "mod Main\nconst A:u8=7;\nfn f(x:Int)->Int{x}\nfn main()->Int{A}"::String<256>;
   let src = Region { offset: p.value.position, size: p.value.len };
   let n = p.value.len::Int;
   let r = register(src, n, Bytes::str_len("mod Main"::String));
   let a_sp = Span {
      start: Bytes::str_len("mod Main\nconst "::String),
      end: Bytes::str_len("mod Main\nconst A"::String),
   };
   let f_sp = Span {
      start: Bytes::str_len("mod Main\nconst A:u8=7;\nfn "::String),
      end: Bytes::str_len("mod Main\nconst A:u8=7;\nfn f"::String),
   };
   let x_sp = Span {
      start: Bytes::str_len("mod Main\nconst A:u8=7;\nfn f("::String),
      end: Bytes::str_len("mod Main\nconst A:u8=7;\nfn f(x"::String),
   };
   let i_sp = Span {
      start: Bytes::str_len("mod Main\nconst A:u8=7;\nfn f(x:Int)->"::String),
      end: Bytes::str_len("mod Main\nconst A:u8=7;\nfn f(x:Int)->Int"::String),
   };
   let a = Table::lookup(src, r.tb, a_sp);
   let f = Table::lookup(src, r.tb, f_sp);
   Assert::check((r.err == 0) && (r.tb.n == 3), "one row per declaration: one const and two fns");
   Assert::check((a.kind == 2) && (a.code == 5),
      "`A`'s row is a const of u8 — the type its declaration spells");
   Assert::check(a.at == Bytes::str_len("mod Main\nconst A:u8="::String),
      "and it stands exactly where `A`'s initializer stands");
   Assert::check(eval_const_init(src, n, a.at, r.tb, a.code).value == 7,
      "so the row reads back the declaration's own number");
   Assert::check((f.kind == 3) && (f.at == Bytes::str_len("mod Main\nconst A:u8=7;\nfn f(x:Int)->Int{"::String)),
      "`f`'s row stands exactly where its body stands");
   Assert::check(fn_ref(src, n, r.tb, f_sp).ps.n == 1,
      "and its one parameter is read at the row, in place");
   Assert::check(Table::lookup(src, Table::empty_table(), a_sp).kind == 0,
      "before registration `A` is nobody's name");
   Assert::check(Table::lookup(src, r.tb, x_sp).kind == 0,
      "a parameter is a frame binding, never a row");
   Assert::check(Table::lookup(src, r.tb, i_sp).kind == 1,
      "and the seeded `Int` row answers out of the same table");
}

// The emitter folds a call from outside the cycle and must reach the SAME
// verdict the cycle reaches on it: the same body, the same bindings, the
// same envelopes (Law 2).
test fn a_called_body_folds_the_same_from_outside_the_cycle() -> Unit {
   let p = "mod Main\nfn s(x:Int,y:Int)->Int{x+y}\nfn m()->Int{s(10,12)}"::String;
   let head = "mod Main\nfn s(x:Int,y:Int)->Int{x+y}\nfn m()->Int{"::String;
   let src = Bytes::of_str(p);
   let n = Bytes::str_len(p);
   let tb = register(src, n, Bytes::str_len("mod Main"::String)).tb;
   let nm = Lexer::next_token(src, n, Bytes::str_len("mod Main\nfn "::String));
   let fr = fn_ref(src, n, tb, nm.span);
   let f1 = bind(empty_frame(), param_span(fr.ps, 0), 10);
   let f2 = bind(f1, param_span(fr.ps, 1), 12);
   let out = eval_called_body(src, n, fr.body, tb, f2, 0);
   let inside = prog_out(p, head);
   Assert::check(fr.found && (fr.ps.n == 2), "the row names the callee and its two params");
   Assert::check(out.err == 0 && out.value == 22, "the caller-built frame folds the body");
   Assert::check((out.err == inside.err) && (out.value == inside.value), "the in-eval call reaches the same verdict");
}

// ── the plex: the Σ-layout law and the field projection ───────────────────
// A whole program's table, at the wider size class: the same two rep words
// `body_str256` reads. Byte offsets are computed from prefixes, never
// counted.

fn src256(s: String<256>) -> Region = Region { offset: s.value.position, size: s.value.len }

fn len256(s: String<256>) -> Int = s.value.len::Int

fn tb256(s: String<256>) -> Reg =
   register(src256(s), len256(s), Bytes::str_len("mod Main"::String))

fn span_at(src: Region, len: Int, pos: Int) -> Span = Lexer::next_token(src, len, pos).span

test fn the_field_layout_law_is_the_prefix_sum_of_the_declared_widths() -> Unit {
   let p = "mod Main\nrecord Address { Street: Int }\nrecord Person { Home: Address, Age: Int }\nfn main() -> Int { 1 }"::String<256>;
   let src = src256(p);
   let n = len256(p);
   let tb = tb256(p).tb;
   let addr = Table::lookup(src, tb, span_at(src, n, len256("mod Main\nrecord "::String<256>)));
   let pers = Table::lookup(src, tb, span_at(src, n, len256("mod Main\nrecord Address { Street: Int }\nrecord "::String<256>)));
   Assert::check(tb256(p).err == 0, "the two records register in declaration order");
   Assert::check((addr.kind == 4) && (addr.size == 64), "one Int field: the record IS its field's width");
   Assert::check((pers.kind == 4) && (pers.size == 128),
      "a record-typed field contributes THAT row's size — the Σ-law composes over rows");
   Assert::check(pers.code == 0, "no scalar spelling names a record's type");
}

test fn a_field_projection_names_the_fields_own_type() -> Unit {
   let p = "mod Main\nrecord Address { Street: Int }\nrecord Person { Home: Address, Age: Int }\nfn main() -> Int { 1 }"::String<256>;
   let src = src256(p);
   let n = len256(p);
   let tb = tb256(p).tb;
   let addr = span_at(src, n, len256("mod Main\nrecord "::String<256>));
   let street = span_at(src, n, len256("mod Main\nrecord Address { "::String<256>));
   let pers = span_at(src, n, len256("mod Main\nrecord Address { Street: Int }\nrecord "::String<256>));
   let home = span_at(src, n, len256("mod Main\nrecord Address { Street: Int }\nrecord Person { "::String<256>));
   let age = span_at(src, n, len256("mod Main\nrecord Address { Street: Int }\nrecord Person { Home: Address, "::String<256>));
   let f_home = proj_of(src, n, tb, pers, home);
   let f_age = proj_of(src, n, tb, pers, age);
   let f_street = proj_of(src, n, tb, addr, street);
   Assert::check(((f_home.found && (f_home.code == 0)) && (f_home.size == 64)) && (f_home.offset == 0),
      "`Person::Home` is the Address type, 64 bits wide, at the record's first bit");
   Assert::check(f_home.row == Table::index_of(src, tb, addr),
      "and it names the row that type IS — a projection is almost that row's alias");
   Assert::check(((f_age.found && (f_age.code == 1)) && (f_age.size == 64)) && (f_age.offset == 64),
      "`Person::Age` is Int, and its offset is the prefix sum of what stands before it");
   Assert::check(f_age.row == (0 - 1), "an Int field names no record row");
   Assert::check((f_street.found && (f_street.index == 0)) && (f_street.offset == 0),
      "`Address::Street` is the first field of its own record");
   Assert::check(!proj_of(src, n, tb, pers, street).found, "a field that record does not declare is the absence");
   Assert::check(!proj_of(src, n, tb, street, street).found, "a `T` that is no record row answers nothing");
   Assert::check(!proj_of(src, n, tb, span_at(src, n, len256("mod Main\nrecord Address { Street: Int }\nrecord Person { Home: Address, Age: Int }\nfn "::String<256>)), street).found,
      "and a `T` that is a row of another kind answers nothing either — a fn has no fields");
   Assert::check(!proj_of(src, n, tb, addr, home).found, "and neither does the other record's field word");
}

test fn a_field_type_off_the_roster_leaves_the_table_empty() -> Unit {
   let scalar = tb256("mod Main\nrecord P { x: u8 }\nfn main() -> Int { 1 }"::String<256>);
   let cyclic = tb256("mod Main\nrecord P { x: P }\nfn main() -> Int { 1 }"::String<256>);
   let dup = tb256("mod Main\nrecord P { x: Int, x: Int }\nfn main() -> Int { 1 }"::String<256>);
   let ok = tb256("mod Main\nrecord P { x: Int }\nfn main() -> Int { 1 }"::String<256>);
   Assert::check(scalar.err == 1, "a scalar other than Int is not a field type this vertical carries");
   Assert::check(cyclic.err == 1, "a record naming itself is refused before any size is computed");
   Assert::check(dup.err == 9, "a repeated field name is the duplicate law");
   Assert::check((ok.err == 0) && (ok.tb.n == 2), "the record and the fn each take one row");
}

test fn the_field_walk_reads_the_declaration_in_place() -> Unit {
   let s = "x: Int, y: Int }"::String<256>;
   let fs = parse_fields(src256(s), len256(s), 0);
   let over = "a: Int, b: Int, c: Int, d: Int, e: Int }"::String<256>;
   let empty = "}"::String<256>;
   Assert::check((fs.err == 0) && (fs.n == 2), "two fields, read where they stand");
   Assert::check(fs.after == len256(s), "the walk ends past the closing brace");
   Assert::check(!fields_dup(src256(s), fs), "two different field words are not one word");
   Assert::check(parse_fields(src256(over), len256(over), 0).err == 17, "a fifth field names the field-count law");
   Assert::check(parse_fields(src256(empty), len256(empty), 0).err == 1, "an empty field list is no record");
}

// The input idiom's law over the two mutation productions: the SKIP admits
// them — the grammatical skip walks a declared SUPERSET, and Gen is the
// module that reads them — while this module's fold refuses both as err 1,
// exactly as it refuses the qualified call and the ascription atom. Folding
// a mutation is a different vertical; the refusal is what says so.
test fn the_skip_admits_the_mutation_spellings_and_the_fold_refuses_them() -> Unit {
   let binder = "let mut w: W = W { a: 1, b: 40 };\nw.a"::String<256>;
   Assert::check(skip_body256(binder) == binder.value.len::Int, "the mutable binder is one let of the shape");
   let store = "let mut w: W = W { a: 1, b: 40 };\nw.a with mut w.a + 1;\nw.a"::String<256>;
   Assert::check(skip_body256(store) == store.value.len::Int, "a store statement stands between the lets and the tail");
   let nested = "let mut q: Q = Q { h: A { s: 1 }, g: 2 };\nq.h.s with mut 4;\nq.g"::String<256>;
   Assert::check(skip_body256(nested) == nested.value.len::Int, "a nested path composes in the target too");
   let five = "let mut w: W = W { a: 1 };\nw.a with mut 1;\nw.a with mut 2;\nw.a with mut 3;\nw.a with mut 4;\nw.a with mut 5;\nw.a\n"::String<256>;
   Assert::check(skip_body256(five) == (0 - 4), "a fifth store is the store envelope, not the let envelope");
   Assert::check(store_path_at(Bytes::of_str("w.a with mut 1;"::String), 15, 0) == 3, "`with` is what makes a path a target");
   Assert::check(store_path_at(Bytes::of_str("w.a + 1"::String), 7, 0) == (0 - 1), "and the same three tokens without it are a value");
   Assert::check(store_path_at(Bytes::of_str("w with mut 1;"::String), 13, 0) == (0 - 1), "a target is a PATH — a bare name names no field");
}

// ── the list type spelling — the machine's word on the ONE walk ────────────

test fn a_list_type_is_one_walk_over_its_element_and_its_bound() -> Unit {
   let ok = "List<Int, 4>"::String<256>;
   let lt = list_ty_at(src256(ok), len256(ok), 0);
   let tail = "List<Person, 2> = ["::String<256>;
   let rl = list_ty_at(src256(tail), len256(tail), 0);
   Assert::check(((lt.err == 0) && (lt.n == 4)) && (lt.after == len256(ok)),
      "the one walk reads the element, the bound and the position past the `>`");
   Assert::check(Token::span_is(src256(ok), lt.elem, "Int"::String),
      "and it carries the element's NAME, not a row — the table is no part of this grammar");
   Assert::check((rl.err == 0) && (rl.n == 2), "a record element walks exactly as the leaf does");
   Assert::check(rl.after == Bytes::str_len("List<Person, 2>"::String),
      "the walk stops on the `>` and leaves everything after it to its caller");
}

test fn a_list_bound_is_its_declared_envelope_both_directions() -> Unit {
   let one = "List<Int, 1>"::String<256>;
   let full = "List<Int, 16>"::String<256>;
   let zero = "List<Int, 0>"::String<256>;
   let over = "List<Int, 17>"::String<256>;
   let huge = "List<Int, 99999999999999999999>"::String<256>;
   Assert::check(list_ty_at(src256(one), len256(one), 0).err == 0, "one element is a reservation");
   Assert::check(list_ty_at(src256(full), len256(full), 0).n == Table::MAX_LIST_N,
      "sixteen is the envelope, and the walk carries the very number the envelope names");
   Assert::check(list_ty_at(src256(zero), len256(zero), 0).err == 20,
      "a reservation of no elements has no width (Law 1)");
   Assert::check(list_ty_at(src256(over), len256(over), 0).err == 20,
      "and a seventeenth has no row to stand in — over-cover is as wrong as under (Law 4)");
   Assert::check(list_ty_at(src256(huge), len256(huge), 0).err == 20,
      "a bound past the fold word stands outside the envelope too, by that one law and no second");
}

test fn a_spelling_that_is_not_a_list_type_is_no_shape() -> Unit {
   let no_bound = "List<Int>"::String<256>;
   let no_elem = "List<4, 4>"::String<256>;
   let no_head = "Vec<Int, 4>"::String<256>;
   let no_close = "List<Int, 4"::String<256>;
   Assert::check(list_ty_at(src256(no_bound), len256(no_bound), 0).err == 1, "a list type carries both arguments");
   Assert::check(list_ty_at(src256(no_elem), len256(no_elem), 0).err == 1, "the element is a type NAME, never a number");
   Assert::check(list_ty_at(src256(no_head), len256(no_head), 0).err == 1, "`List` is the one head this walk spells");
   Assert::check(list_ty_at(src256(no_close), len256(no_close), 0).err == 1, "and an unclosed spelling is no spelling");
}

test fn the_element_type_law_is_the_field_rosters_own() -> Unit {
   let p = "mod Main\nrecord P { x: Int }\nfn main() -> Int { 1 }\nList<Int, 4>List<P, 4>List<Nope, 4>List<main, 4>"::String<256>;
   let src = src256(p);
   let n = len256(p);
   let tb = tb256(p).tb;
   let leaf = list_ty_at(src, n, len256("mod Main\nrecord P { x: Int }\nfn main() -> Int { 1 }\n"::String<256>));
   let plex = list_ty_at(src, n, leaf.after);
   let nope = list_ty_at(src, n, plex.after);
   let fnrow = list_ty_at(src, n, nope.after);
   Assert::check(list_is_int(src, leaf) && (list_erow(src, tb, leaf) == (0 - 1)),
      "`Int` is the leaf element, and the leaf's row index is -1 — `Field.row`'s own convention");
   Assert::check(list_ty_ok(src, tb, leaf), "and the leaf is a lawful element type");
   Assert::check(list_ty_ok(src, tb, plex) && (list_erow(src, tb, plex) == Table::index_of(src, tb, plex.elem)),
      "a record ALREADY REGISTERED is the other element, and it names that record's own row");
   Assert::check(!list_ty_ok(src, tb, nope), "a name no row spells is no element type");
   Assert::check(!list_ty_ok(src, tb, fnrow),
      "and a row of another kind is not one either — a fn has no width to stride by");
}

// The list spellings' law over the skip: the SKIP admits the annotated
// binder, the literal and the index path wherever they stand — it walks a
// declared SUPERSET and carries no table at all — and WHICH of them names a
// value is the fold's question, asked against the table registration built.
// A binder whose declared type names no row of the table in hand is err 1,
// the absence, exactly as an undeclared name is.
test fn the_skip_admits_the_list_spellings_whatever_the_table_holds() -> Unit {
   let binder = "let xs: List<Int, 4> = [40, 2];\nxs[0] + xs[1]"::String<256>;
   Assert::check(skip_body256(binder) == binder.value.len::Int,
      "the annotated binder, the literal and two index atoms are one body's shape");
   let mutable = "let mut xs: List<Int, 4> = [40, 2];\nxs[0] with mut 3;\nxs[1]"::String<256>;
   Assert::check(skip_body256(mutable) == mutable.value.len::Int,
      "and the mutable binder carries a store aimed at an index");
   let plex = "let mut ns: List<P, 2> = [P { a: 1 }, P { a: 2 }];\nns[1] with mut P { a: 3 };\nns[1].a"::String<256>;
   Assert::check(skip_body256(plex) == plex.value.len::Int,
      "a record element composes both projections in one path — one operator, two projections (Law 2)");
   Assert::check(body_str("let xs: List<Int, 4> = [40, 2];\nxs[0] + xs[1]"::String).err == 1,
      "and against the SEEDED table — every scalar leaf and no declaration — the very same body is err 1: a USE registers an instantiation, and nothing registered this one");
}

test fn the_list_literal_and_the_index_are_each_their_own_envelope() -> Unit {
   let full = "let xs: List<Int, 16> = [1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16];\nxs[0]"::String<256>;
   let over = "let xs: List<Int, 16> = [1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17];\nxs[0]"::String<256>;
   let bound = "let xs: List<Int, 17> = [1];\nxs[0]"::String<256>;
   Assert::check(skip_body256(full) == full.value.len::Int, "sixteen elements is the literal's envelope");
   Assert::check(skip_body256(over) == (0 - 1),
      "a seventeenth fits no reservation this compiler computes, so it is not the shape");
   Assert::check(skip_body256(bound) == (0 - 5),
      "and a bound past the envelope leaves the skip carrying its OWN number, as -3 and -4 do");
   Assert::check(store_path_at(Bytes::of_str("xs[0] with mut 1;"::String), 17, 0) == 5,
      "an index makes a path a target exactly as a field word does");
   Assert::check(store_path_at(Bytes::of_str("xs[0] + 1"::String), 9, 0) == (0 - 1),
      "and the same tokens without `with` are a value");
}

// ── registration: the instantiations become rows ──────────────────────────
// A list type has no declaration of its own, so its USE is what registers
// it, and the registry's own laws answer for it unchanged: one row per
// DISTINCT `(erow, n)`, the element's row must already stand in the table,
// and a fifth instantiation has no row to stand in.

test fn one_instantiation_registers_once_however_many_binders_spell_it() -> Unit {
   let p = "mod Main\nfn f() -> Int { let a: List<Int, 4> = [1]; 1 }\nfn main() -> Int { let b: List<Int, 4> = [2]; let c: List<Int, 8> = [3]; let d = 1; 1 }"::String<256>;
   let r = tb256(p);
   let l4 = Table::list_index(r.tb, 0 - 1, 4);
   let l8 = Table::list_index(r.tb, 0 - 1, 8);
   Assert::check(r.err == 0, "the two fns and the instantiations their bodies spell all register");
   Assert::check(r.tb.n == 4,
      "two fn rows and TWO list rows: the same spelling in two bodies is one row, and the unannotated binder names no type at all");
   Assert::check((l4 == 2) && (l8 == 3),
      "the instantiations follow the declarations, in the order the bodies spell them");
   Assert::check(Table::row_of(r.tb, l4).kind == 5, "each is the structural row, kind 5");
   Assert::check((Table::row_of(r.tb, l4).n == 4) && (Table::row_of(r.tb, l4).erow == (0 - 1)),
      "carrying the bound it was spelled with and the leaf's own -1");
   Assert::check(Table::list_index(r.tb, 0 - 1, 2) == (0 - 1),
      "and an instantiation no binder spells has no row — a USE is what makes one, and nothing else does");
}

test fn the_element_registration_reads_is_a_record_row_already_standing() -> Unit {
   let plex = tb256("mod Main\nrecord P { a: Int }\nfn main() -> Int { let xs: List<P, 2> = [1]; 1 }"::String<256>);
   let unknown = tb256("mod Main\nfn main() -> Int { let xs: List<Nope, 4> = [1]; 1 }"::String<256>);
   let fnrow = tb256("mod Main\nfn main() -> Int { let xs: List<main, 4> = [1]; 1 }"::String<256>);
   let cnst = tb256("mod Main\nconst K: Int = 1;\nfn main() -> Int { let xs: List<K, 4> = [1]; 1 }"::String<256>);
   let after = tb256("mod Main\nfn main() -> Int { let xs: List<P, 4> = [1]; 1 }\nrecord P { a: Int }"::String<256>);
   Assert::check((plex.err == 0) && (Table::list_index(plex.tb, 0, 2) == 2),
      "a record element names THAT record's row — row 0, the record every walk registers first");
   Assert::check(unknown.err == 1, "a name no row spells is no element type");
   Assert::check(fnrow.err == 1, "a fn row is not one either — it has no width to stride by");
   Assert::check(cnst.err == 1, "and neither is a const row: the element roster is `field_ty_ok`'s, one axis over");
   Assert::check(after.err == 1,
      "a record standing AFTER the body that names it is no row when the body is read — the order rule, structurally (Law 1)");
}

test fn a_fifth_distinct_instantiation_is_the_row_caps_own_refusal() -> Unit {
   let four = "mod Main\nfn f() -> Int { let a: List<Int, 1> = [1]; let b: List<Int, 2> = [1]; let c: List<Int, 3> = [1]; let d: List<Int, 4> = [1]; 1 }\nfn main() -> Int { let e: List<Int, 4> = [1]; 1 }"::String<256>;
   let five = "mod Main\nfn f() -> Int { let a: List<Int, 1> = [1]; let b: List<Int, 2> = [1]; let c: List<Int, 3> = [1]; let d: List<Int, 4> = [1]; 1 }\nfn main() -> Int { let e: List<Int, 5> = [1]; 1 }"::String<256>;
   Assert::check((tb256(four).err == 0) && (tb256(four).tb.n == 6),
      "four instantiations and a fifth SPELLING of one of them: two fn rows and four list rows");
   Assert::check(tb256(five).err == 19,
      "a fifth DISTINCT one has no row to stand in — MAX_LISTS is a row cap, the record cap's twin (Law 1)");
}

// A parameter's list spelling is a USE exactly as a binder's is: the same
// walk reads it, the same monomorphisation law registers it, and the same
// row cap refuses the fifth. One spelling in a signature and in a binder is
// ONE row — the identity is structural, wherever it stands.
test fn a_parameters_spelling_registers_the_same_instantiation_row() -> Unit {
   let shared = tb256("mod Main\nfn f(xs: List<Int, 4>) -> Int { xs[0] }\nfn main() -> Int { let ys: List<Int, 4> = [1]; 1 }"::String<256>);
   let four = tb256("mod Main\nfn f(a: List<Int, 1>, b: List<Int, 2>, c: List<Int, 3>, d: List<Int, 4>) -> Int { 1 }\nfn main() -> Int { let e: List<Int, 4> = [1]; 1 }"::String<256>);
   let five = tb256("mod Main\nfn f(a: List<Int, 1>, b: List<Int, 2>, c: List<Int, 3>, d: List<Int, 4>) -> Int { 1 }\nfn main() -> Int { let e: List<Int, 5> = [1]; 1 }"::String<256>);
   Assert::check((shared.err == 0) && (shared.tb.n == 3),
      "two fn rows and ONE list row: the parameter and the binder spell one instantiation");
   Assert::check((four.err == 0) && (four.tb.n == 6),
      "four parameters are four instantiations, and a binder's respelling of one adds no row");
   Assert::check(five.err == 19,
      "a fifth DISTINCT one through a binder has no row to stand in — the cap counts uses wherever they stand (Law 1)");
}
