mod Recognize

// The recognizer: lexer tokens → the ONE accepted program shape,
//
//    mod Main
//    [record NAME { f: T, ... }]*               — all records first
//    [const NAME: T = <expr>;]*                 — then all consts
//    [fn NAME(P: Int, ...) -> Int { body }]+    — one of them named main
//
// where T is any scalar spelling the registry's `scalar_code` names — the
// seeded rows of Table.ckh's coherence table: Int/i64, i8,
// i16, i32, u8, u16/Size, u32, byte, Bool, bit, Char — and nothing else
// (u64 is STRUCK until the fold word can spell all of it — Law 4 forbids
// shipping half a range under a whole name); a body is `let NAME = <expr>;`
// or `let mut NAME: T = T { … };` bindings, then `PATH with mut <expr>;`
// store statements, then a tail <expr>, and <expr> is the constant-expression
// grammar the sibling module Eval owns. Value laws judge what folds: every
// const initializer folds, referenced or not, and a fn body folds AT ITS
// CALLS — an uncalled body is judged by shape alone, the bootstrap's own
// verdict (probe: a dead `1 / 0` body runs to main's number; pinned by
// corpus exit_dead_fn_42.ck and the test below).
// The two mutation spellings are RUNTIME constructs: the shape admits them
// so ONE grammar serves both paths, and this module's FOLD refuses both —
// a store statement is err 1 here, and `mut` is not the name a `let`
// expects. Gen is where they lower (Gen.ckh).
// The whole program folds to ONE number at compile time (Law 1); that
// number is the exit immediate, so it lies in 0..=255 (Law 4: nothing
// truncates, no slack).
//
// Every refusal is an ordinary returned Outcome, never a crash. The `err`
// table is shared verbatim with Eval's EvalOut.err:
//
//     1  shape (incl. unknown name)       8  paren depth > 8
//     2  program value outside 0..=255    9  duplicate name
//     3  value outside its width         10  call chain > 8
//     4  divisor is zero                 11  call arity mismatch
//     5  Int overflow (checked i64)      12  fn count > 8
//     6  const cycle                     13  param count > 4
//     7  const count > 8                 14  let count > 4
//                                        16  record count > 4
//                                        17  field count > 4
//                                        18  store count > 4
//
// The walk holds no token buffer: each step pulls one token and carries the
// next byte position in the frame the compiler placed. Pass 1 is shape only;
// then ONE registration pass (Eval::register) puts every declared name in
// the ONE coherence table, and every pass after it — the const folds, the
// body fold, the emitter — reads rows. No cursor, no growth, nothing
// runtime-shaped (Law 1).

// One walk step's verdict: `err` 0 carries the position after what was
// walked; any other `err` names the refusing law and `pos` is -1.
record Step { err: Int, pos: Int }

// ── the envelopes — every count the shape admits is a number read from
// source (Law 1), each declared ONCE: the record, const and fn caps and the
// field cap in Table.ckh (the first three ARE the registry's capacity, and
// the fourth is one row's own layout), the parameter cap in Eval.ckh. This
// module's guards and Eval's pigeonhole theorems read those same
// declarations. Each guard fires BEFORE its walk recurses, so no input can
// reach a rec<N> reservation. ─────────────────────────────────────────────

// ── outcomes ──────────────────────────────────────────────────────────────

fn err_out(e: Int) -> Outcome = Outcome { ok: false, err: e, value: 0 }

fn range_err() -> Outcome = err_out(2)

fn shape_step() -> Step = Step { err: 1, pos: 0 - 1 }

// A walked-to position becomes a step verdict: -2 is Eval's paren envelope
// (err 8), any other negative is the shape (err 1).
fn step_of(p: Int) -> Step {
   if p == (0 - 2) { Step { err: 8, pos: 0 - 1 } }
   else if p < 0 { shape_step() }
   else { Step { err: 0, pos: p } }
}

// ── the declaration grammar, token by token ───────────────────────────────
// Kind codes are Lexer::kind_code's published table: 101 KwMod, 104 KwFn,
// 106 KwRecord, 111 KwConst, 1 Ident, 2 IntLit, 40 LBrace, 41 RBrace,
// 42 LParen, 43 RParen, 51 Colon, 52 Semi, 53 Comma, 54 Dot, 57 Arrow,
// 59 Eq, 98 Eof.

// The declared width of a const ascription: the code Eval's `scalar_code`
// assigns that spelling, or -1 when no scalar wears it. Every roster
// spelling is an ordinary Ident (kind 1) to the lexer — its keyword table
// holds no type word, `true` and `false` (140, 141) being its only value
// words — so kind 1 is the one kind an ascription may wear, and the code
// alone decides. One table, read here and by Eval: one name, one meaning.
fn const_type_code(src: Region, len: Int, pos: Int) -> Int {
   if pos < 0 { 0 - 1 }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) != 1 { 0 - 1 } else { Table::scalar_code(src, t) }
   }
}

// The position after a lawful ascription word; a spelling no scalar wears
// is the shape refusal.
fn const_type_after(src: Region, len: Int, pos: Int) -> Int {
   if pos < 0 { pos }
   else if const_type_code(src, len, pos) < 0 { 0 - 1 }
   else {
      let t = Lexer::next_token(src, len, pos);
      t.span.end
   }
}

// `NAME { f: T, … }` from just after the `record` keyword. The field
// grammar has ONE walk — Eval's, the same one registration reads — so the
// shape pass and the registry can never disagree about what a field list is
// (Law 2). WHICH types the fields may wear is registration's law, because
// it needs the table this pass has not built yet.
fn record_decl(src: Region, len: Int, pos: Int) -> Step {
   let nm = Expect::kind(src, len, pos, 1);
   let pb = Expect::kind(src, len, nm, 40);
   if pb < 0 { shape_step() }
   else {
      let fs = Eval::parse_fields(src, len, pb);
      if fs.err != 0 { Step { err: fs.err, pos: 0 - 1 } } else { Step { err: 0, pos: fs.after } }
   }
}

// `NAME: T = <expr>;` from just after the `const` keyword.
fn const_decl(src: Region, len: Int, pos: Int) -> Step {
   let nm = Expect::kind(src, len, pos, 1);
   let pc = Expect::kind(src, len, nm, 51);
   let pt = const_type_after(src, len, pc);
   let pe = Expect::kind(src, len, pt, 59);
   let px = Eval::skip_expr(src, len, pe);
   step_of(Expect::kind(src, len, px, 52))
}

// A parameter's declared type — `Int`, or a list type spelling read by
// Eval's ONE walk (`list_ty_at`): a signature's roster and a binder's are
// the same two walks, so no second grammar of a type can drift from them
// (Law 2). A list bound outside its envelope is err 20 here, the very law
// `fn_decl` maps off a binder's -5; every other refusal is the shape.
fn param_ty_step(src: Region, len: Int, pos: Int) -> Step {
   if pos < 0 { shape_step() }
   else if !Eval::is_list_ty(src, len, pos) { step_of(Expect::word(src, len, pos, "Int"::String)) }
   else {
      let lt = Eval::list_ty_at(src, len, pos);
      if lt.err == 20 { Step { err: 20, pos: 0 - 1 } }
      else if lt.err != 0 { shape_step() }
      else { Step { err: 0, pos: lt.after } }
   }
}

// `NAME: TYPE` parameters, comma-separated, from just after the `(`, TYPE
// being `param_ty_step`'s one roster. The `)` is the caller's to expect, so
// a met walk stops on it unconsumed. rec<4>: Eval::MAX_PARAMS refuses the
// fifth parameter before recursing, and the walk recurses only past a
// comma — 4 recursive calls is the whole envelope.
fn rec<4> walk_params(src: Region, len: Int, pos: Int, n: Int) -> Step {
   if pos < 0 { shape_step() }
   else if n >= Eval::MAX_PARAMS { Step { err: 13, pos: 0 - 1 } }
   else {
      let t = Lexer::next_token(src, len, pos);
      if (n == 0) && (Lexer::kind_code(t.kind) == 43) { Step { err: 0, pos: pos } }
      else {
         let nm = Expect::kind(src, len, pos, 1);
         let pc = Expect::kind(src, len, nm, 51);
         let pt = param_ty_step(src, len, pc);
         if pt.err != 0 { pt }
         else {
            let cm = Lexer::next_token(src, len, pt.pos);
            if Lexer::kind_code(cm.kind) == 53 { walk_params(src, len, cm.span.end, n + 1) }
            else { Step { err: 0, pos: pt.pos } }
         }
      }
   }
}

// `NAME(params) -> Int { body }` from just after the `fn` keyword. The
// body is Eval's grammar: -2 is the paren envelope (err 8), -3 is the let
// envelope (err 14), -4 the store envelope (err 18), -5 a binder's list
// bound outside `1..=Table::MAX_LIST_N` (err 20).
fn fn_decl(src: Region, len: Int, pos: Int) -> Step {
   let pp = fn_params(src, len, pos);
   if pp.err != 0 { pp }
   else {
      let pb = fn_body_at(src, len, pos);
      let pe = Eval::skip_body(src, len, pb);
      if pe == (0 - 3) { Step { err: 14, pos: 0 - 1 } }
      else if pe == (0 - 4) { Step { err: 18, pos: 0 - 1 } }
      else if pe == (0 - 5) { Step { err: 20, pos: 0 - 1 } }
      else { step_of(Expect::kind(src, len, pe, 41)) }
   }
}

// `NAME(` then the parameter list, stopping on the `)` unconsumed.
fn fn_params(src: Region, len: Int, pos: Int) -> Step {
   let nm = Expect::kind(src, len, pos, 1);
   let pl = Expect::kind(src, len, nm, 42);
   walk_params(src, len, pl, 0)
}

// The body position of a fn declaration — just after its `{`; the name
// token's start is where the re-walk begins.
fn fn_body_at(src: Region, len: Int, pos: Int) -> Int {
   let pp = fn_params(src, len, pos);
   if pp.err != 0 { 0 - 1 }
   else {
      let pr = Expect::kind(src, len, pp.pos, 43);
      let pa = Expect::kind(src, len, pr, 57);
      let pi = Expect::word(src, len, pa, "Int"::String);
      Expect::kind(src, len, pi, 40)
   }
}

// The one declaration stepper every pass shares: read whatever declaration
// stands at `pos`, name and end position together.
fn next_decl(src: Region, len: Int, pos: Int) -> Decl {
   let kw = Lexer::next_token(src, len, pos);
   let code = Lexer::kind_code(kw.kind);
   let nm = Lexer::next_token(src, len, kw.span.end);
   if code == 111 { decl_of(1, nm, const_decl(src, len, kw.span.end)) }
   else if code == 104 { decl_of(2, nm, fn_decl(src, len, kw.span.end)) }
   else if code == 106 { decl_of(3, nm, record_decl(src, len, kw.span.end)) }
   else { Decl { kind: 0, err: 0, name: kw, after: pos } }
}

fn decl_of(kind: Int, nm: Token, s: Step) -> Decl =
   Decl { kind: kind, err: s.err, name: nm, after: s.pos }

// ── pass 1 — shape, counts, duplicates; no value is folded here, so the
// later passes can trust every declaration's shape ────────────────────────

// The record declarations, at the head of the section, in source order.
// They stand FIRST because a field's type must already be a row when its
// declaration is read — the order rule that makes nesting acyclic — and a
// const's ascription is a scalar leaf's, never a record's, so nothing above
// them needs them. rec<4>: Table::MAX_RECORDS refuses the fifth before
// recursing.
fn rec<4> walk_records(src: Region, len: Int, pos: Int, n: Int) -> Step {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) != 106 { Step { err: 0, pos: pos } }
   else if n >= Table::MAX_RECORDS { Step { err: 16, pos: 0 - 1 } }
   else {
      let d = next_decl(src, len, pos);
      if d.err != 0 { Step { err: d.err, pos: 0 - 1 } }
      else { walk_records(src, len, d.after, n + 1) }
   }
}

// The const declarations, in source order. rec<8>: Table::MAX_CONSTS refuses
// the ninth before recursing, so 8 recursive calls is the envelope.
fn rec<8> walk_consts(src: Region, len: Int, pos: Int, n: Int) -> Step {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) != 111 { Step { err: 0, pos: pos } }
   else if n >= Table::MAX_CONSTS { Step { err: 7, pos: 0 - 1 } }
   else {
      let d = next_decl(src, len, pos);
      if d.err != 0 { Step { err: d.err, pos: 0 - 1 } }
      else { walk_consts(src, len, d.after, n + 1) }
   }
}

// The fn declarations, in source order — they follow every const, so a
// const past this point is left to the Eof expectation to refuse. rec<8>:
// Table::MAX_FNS refuses the ninth before recursing.
fn rec<8> walk_fns(src: Region, len: Int, pos: Int, n: Int) -> Step {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) != 104 { Step { err: 0, pos: pos } }
   else if n >= Table::MAX_FNS { Step { err: 12, pos: 0 - 1 } }
   else {
      let d = next_decl(src, len, pos);
      if d.err != 0 { Step { err: d.err, pos: 0 - 1 } }
      else { walk_fns(src, len, d.after, n + 1) }
   }
}

// The body position of the fn named `main`, or -1 — the shape names
// exactly one entry point, and the duplicate law makes it exactly one.
// rec<20>: this walks DECLARATIONS, so the declaration envelope bounds it —
// Table::MAX_CONSTS + Table::MAX_FNS + Table::MAX_RECORDS, the sum of the
// three walks above and NOT Table::MAX_ROWS, which counts the list
// instantiations no declaration spells.
fn rec<20> main_body_at(src: Region, len: Int, pos: Int) -> Int {
   let d = next_decl(src, len, pos);
   if d.kind == 0 { 0 - 1 }
   else if (d.kind == 2) && Token::word_is(src, d.name, "main"::String) {
      fn_body_at(src, len, d.name.span.start)
   }
   else { main_body_at(src, len, d.after) }
}

// ── pass 2 — every const initializer folds, referenced or not: the
// program carries no expression the compiler cannot compute (Law 1). The
// rows carry where each initializer stands and what width it must meet, so
// this pass reads the registry and never the declarations again. rec<24>:
// this walks the ROWS, so Table::MAX_ROWS bounds it — twenty declarations
// and the four list instantiations they spell. The bound itself is a
// literal because `rec<N>` reads an integer token, never a const path.
// ─────────────────────────────────────────────────────────────────────────

fn rec<24> fold_consts(src: Region, len: Int, tb: Table, i: Int) -> Int {
   if i >= tb.n { 0 }
   else {
      let e = Table::row_of(tb, i);
      if e.kind != 2 { fold_consts(src, len, tb, i + 1) }
      else {
         let out = Eval::eval_const_init(src, len, e.at, tb, e.code);
         if out.err != 0 { out.err } else { fold_consts(src, len, tb, i + 1) }
      }
   }
}

// ── the walk ──────────────────────────────────────────────────────────────
// Everything BEFORE main's body is one pipeline, `prepare`, and the refusal
// ORDER is part of it: shape (module head, declarations, Eof, an entry
// point) before duplicates before the const folds before the body. A
// program refused by an earlier law never reaches a later one, so a walk
// past `prepare` may trust every declaration's shape and every const's
// number.

fn bad_prep(e: Int) -> Prep =
   Prep { err: e, sec: 0 - 1, body: 0 - 1, tb: Table::empty_table() }

fn prepare(src: Region, len: Int) -> Prep {
   let pm = Expect::kind(src, len, 0, 101);              // 'mod'
   let sec = Expect::word(src, len, pm, "Main"::String);
   if sec < 0 { bad_prep(1) } else { prep_decls(src, len, sec) }
}

fn prep_decls(src: Region, len: Int, sec: Int) -> Prep {
   let rs = walk_records(src, len, sec, 0);
   if rs.err != 0 { bad_prep(rs.err) } else { prep_consts(src, len, sec, rs.pos) }
}

fn prep_consts(src: Region, len: Int, sec: Int, at: Int) -> Prep {
   let cs = walk_consts(src, len, at, 0);
   if cs.err != 0 { bad_prep(cs.err) }
   else {
      let fs = walk_fns(src, len, cs.pos, 0);
      if fs.err != 0 { bad_prep(fs.err) }
      else if Expect::kind(src, len, fs.pos, 98) < 0 { bad_prep(1) }
      else {
         let body = main_body_at(src, len, sec);
         if body < 0 { bad_prep(1) } else { prep_folds(src, len, sec, body) }
      }
   }
}

// Registration IS the duplicate law: every declaration takes one row, and a
// name that already has a row — a scalar leaf's seeded row included — is
// err 9. There is no second walk comparing names, because there is no second
// registry (Law 2).
fn prep_folds(src: Region, len: Int, sec: Int, body: Int) -> Prep {
   let r = Eval::register(src, len, sec);
   if r.err != 0 { bad_prep(r.err) }
   else {
      let cf = fold_consts(src, len, r.tb, 0);
      if cf != 0 { bad_prep(cf) }
      else { Prep { err: 0, sec: sec, body: body, tb: r.tb } }
   }
}

// The whole recognizer: the pipeline, then main's body folded to ONE number
// (Law 1), then the exit range.
fn recognize(src: Region, len: Int) -> Outcome {
   let p = prepare(src, len);
   if p.err != 0 { err_out(p.err) }
   else { exit_value(Eval::eval_fn_body(src, len, p.body, p.tb)) }
}

// The program's one number as the exit immediate — in 0..=255 or refused;
// a larger or negative number would truncate, and nothing truncates.
fn exit_value(out: EvalOut) -> Outcome {
   if out.err != 0 { err_out(out.err) }
   else if (out.value < 0) || (out.value > 255) { range_err() }
   else { Outcome { ok: true, err: 0, value: out.value } }
}

// Convenience over a String value — the test surface. The width is pinned
// at 256 because a program does not fit the bare `String`'s 64 bytes, and
// `Bytes::of_str`/`str_len` are declared at that bare width; the two rep
// words are read here instead, which is exactly what those two read.
fn recognize_str(s: String<256>) -> Outcome =
   recognize(Region { offset: s.value.position, size: s.value.len }, s.value.len::Int)

fn prepare_str(s: String<256>) -> Prep =
   prepare(Region { offset: s.value.position, size: s.value.len }, s.value.len::Int)

// ── tests — the machine's word (Law 3) ────────────────────────────────────

test fn the_accepted_shape_yields_its_literal() -> Unit {
   let o = recognize_str("mod Main\n\nfn main() -> Int {\n   42\n}\n"::String<256>);
   Assert::check(o.ok, "the canonical program is accepted");
   Assert::check(o.value == 42, "the literal is the outcome value");
}

test fn comments_and_spacing_are_trivia_to_the_shape() -> Unit {
   let o = recognize_str("// c\nmod Main\nfn main() -> Int { 7 }"::String<256>);
   Assert::check(o.ok, "trivia does not change the shape");
   Assert::check(o.value == 7, "the literal still reads through trivia");
}

test fn the_extremes_of_the_exit_range_are_accepted() -> Unit {
   let lo = recognize_str("mod Main\nfn main() -> Int { 0 }"::String<256>);
   let hi = recognize_str("mod Main\nfn main() -> Int { 255 }"::String<256>);
   Assert::check(lo.ok && (lo.value == 0), "0 is a lawful exit immediate");
   Assert::check(hi.ok && (hi.value == 255), "255 is a lawful exit immediate");
}

test fn a_literal_past_the_exit_range_is_a_range_error() -> Unit {
   let o = recognize_str("mod Main\nfn main() -> Int { 256 }"::String<256>);
   Assert::check(!o.ok, "256 cannot be an exit immediate");
   Assert::check(o.err == 2, "the refusal names the range law");
}

test fn a_wrong_module_name_is_a_shape_error() -> Unit {
   let o = recognize_str("mod Other\nfn main() -> Int { 42 }"::String<256>);
   Assert::check(!o.ok, "the shape is mod Main, nothing else");
   Assert::check(o.err == 1, "the refusal names the shape law");
}

test fn a_missing_body_is_a_shape_error() -> Unit {
   let o = recognize_str("mod Main\nfn main() -> Int { }"::String<256>);
   Assert::check(!o.ok, "an empty body has no tail expression");
   Assert::check(o.err == 1, "the refusal names the shape law");
}

test fn a_program_without_main_is_a_shape_error() -> Unit {
   let o = recognize_str("mod Main\nfn other() -> Int { 42 }"::String<256>);
   Assert::check(!o.ok, "the shape names exactly one entry point");
   Assert::check(o.err == 1, "the refusal names the shape law");
}

test fn trailing_tokens_past_the_shape_are_refused() -> Unit {
   let kw = recognize_str("mod Main\nfn main() -> Int { 42 } fn"::String<256>);
   let lit = recognize_str("mod Main\nfn main() -> Int { 42 } 7"::String<256>);
   Assert::check(kw.err == 1, "a dangling keyword is not a declaration");
   Assert::check(lit.err == 1, "the shape ends at Eof, not at the brace");
}

test fn a_hex_literal_is_not_the_decimal_shape() -> Unit {
   let o = recognize_str("mod Main\nfn main() -> Int { 0x2a }"::String<256>);
   Assert::check(!o.ok, "the constant grammar is decimal digits only");
   Assert::check(o.err == 1, "the refusal names the shape law");
}

test fn an_int_const_names_the_exit_code() -> Unit {
   let o = recognize_str("mod Main\nconst C: Int = 42;\nfn main() -> Int { C }"::String<256>);
   Assert::check(o.ok, "the Int-const shape is accepted");
   Assert::check(o.value == 42, "the exit value is the const's");
}

test fn a_u8_const_widens_through_the_coercion() -> Unit {
   let o = recognize_str("mod Main\nconst E: u8 = 42;\nfn main() -> Int { (E)::Int }"::String<256>);
   Assert::check(o.ok, "the u8-const shape is accepted");
   Assert::check(o.value == 42, "the exit value is the const's");
}

test fn a_name_no_declaration_carries_is_a_shape_error() -> Unit {
   let o = recognize_str("mod Main\nconst C: Int = 42;\nfn main() -> Int { D }"::String<256>);
   Assert::check(!o.ok, "a tail naming an undeclared const refuses");
   Assert::check(o.err == 1, "the refusal names the shape law");
}

test fn the_tail_form_matches_the_declared_type_exactly() -> Unit {
   let bare_u8 = recognize_str("mod Main\nconst C: u8 = 42;\nfn main() -> Int { C }"::String<256>);
   let coerced_int = recognize_str("mod Main\nconst C: Int = 42;\nfn main() -> Int { (C)::Int }"::String<256>);
   Assert::check(!bare_u8.ok, "a u8 const needs the explicit widening");
   Assert::check(!coerced_int.ok, "an Int const is already the exit width");
}

test fn a_const_past_the_exit_range_is_a_range_error() -> Unit {
   let o = recognize_str("mod Main\nconst C: Int = 300;\nfn main() -> Int { C }"::String<256>);
   Assert::check(!o.ok, "300 cannot be an exit immediate, named or not");
   Assert::check(o.err == 2, "the refusal names the range law");
}

test fn every_operator_folds_in_the_tail() -> Unit {
   let add = recognize_str("mod Main\nfn main() -> Int { 40 + 2 }"::String<256>);
   let sub = recognize_str("mod Main\nfn main() -> Int { 45 - 3 }"::String<256>);
   let mul = recognize_str("mod Main\nfn main() -> Int { 6 * 7 }"::String<256>);
   let div = recognize_str("mod Main\nfn main() -> Int { 85 / 4 }"::String<256>);
   let rem = recognize_str("mod Main\nfn main() -> Int { 47 % 6 }"::String<256>);
   Assert::check(add.value == 42, "sum folds");
   Assert::check(sub.value == 42, "difference folds");
   Assert::check(mul.value == 42, "product folds");
   Assert::check(div.value == 21, "quotient folds, truncating toward zero");
   Assert::check(rem.value == 5, "remainder folds");
}

test fn multiplication_binds_tighter_than_addition() -> Unit {
   let o = recognize_str("mod Main\nfn main() -> Int { 2 + 8 * 5 }"::String<256>);
   Assert::check(o.ok, "mixed precedence needs no parentheses");
   Assert::check(o.value == 42, "the product folds before the sum");
}

test fn a_same_precedence_chain_needs_its_parentheses() -> Unit {
   let bare = recognize_str("mod Main\nfn main() -> Int { 2 + 3 + 4 }"::String<256>);
   let paired = recognize_str("mod Main\nfn main() -> Int { (2 + 3) + 4 }"::String<256>);
   Assert::check(bare.err == 1, "one operator per level, associativity never assumed");
   Assert::check(paired.ok && (paired.value == 9), "the parenthesized pair folds");
}

test fn parenthesised_groups_nest() -> Unit {
   let o = recognize_str("mod Main\nfn main() -> Int { ((2 + 4) * (5 + 2)) }"::String<256>);
   Assert::check(o.ok, "nested groups are the accepted grammar");
   Assert::check(o.value == 42, "the groups fold inside out");
}

test fn the_paren_envelope_is_eight_deep() -> Unit {
   let at8 = recognize_str("mod Main\nfn main() -> Int { ((((((((7)))))))) }"::String<256>);
   let at9 = recognize_str("mod Main\nfn main() -> Int { (((((((((7))))))))) }"::String<256>);
   Assert::check(at8.ok && (at8.value == 7), "eight levels is the envelope");
   Assert::check(at9.err == 8, "a ninth level names the paren law");
}

test fn a_negative_program_value_is_a_range_error() -> Unit {
   let o = recognize_str("mod Main\nfn main() -> Int { 2 - 5 }"::String<256>);
   Assert::check(!o.ok, "an exit immediate is never negative");
   Assert::check(o.err == 2, "the refusal names the range law");
}

test fn an_intermediate_may_be_negative() -> Unit {
   let o = recognize_str("mod Main\nfn main() -> Int { (2 - 5) + 45 }"::String<256>);
   Assert::check(o.ok, "only the program's own value carries the exit range");
   Assert::check(o.value == 42, "the negative intermediate folds through");
}

test fn a_const_initializer_is_an_expression() -> Unit {
   let o = recognize_str("mod Main\nconst C: Int = 40 + 2;\nfn main() -> Int { C }"::String<256>);
   Assert::check(o.ok, "a const initializer is the same constant grammar");
   Assert::check(o.value == 42, "the initializer folds once");
}

test fn a_const_may_name_another_const() -> Unit {
   let o = recognize_str("mod Main\nconst A: Int = 21;\nconst B: Int = A * 2;\nfn main() -> Int { B }"::String<256>);
   Assert::check(o.ok, "a const chain folds");
   Assert::check(o.value == 42, "the chain's number reaches the exit");
}

test fn a_const_may_name_one_declared_later() -> Unit {
   let o = recognize_str("mod Main\nconst A: Int = B + 2;\nconst B: Int = 40;\nfn main() -> Int { A }"::String<256>);
   Assert::check(o.ok, "declaration order is not resolution order");
   Assert::check(o.value == 42, "the forward reference folds");
}

test fn a_const_cycle_is_refused() -> Unit {
   let pair = recognize_str("mod Main\nconst A: Int = B;\nconst B: Int = A;\nfn main() -> Int { 1 }"::String<256>);
   let self_ref = recognize_str("mod Main\nconst A: Int = A;\nfn main() -> Int { 1 }"::String<256>);
   Assert::check(pair.err == 6, "two consts naming each other name the cycle law");
   Assert::check(self_ref.err == 6, "a const naming itself names the cycle law");
}

test fn every_const_initializer_folds_referenced_or_not() -> Unit {
   let o = recognize_str("mod Main\nconst A: Int = 1 / 0;\nfn main() -> Int { 42 }"::String<256>);
   Assert::check(o.err == 4, "an unreferenced initializer is still computed");
}

test fn a_repeated_declaration_name_is_refused() -> Unit {
   let c = recognize_str("mod Main\nconst A: Int = 1;\nconst A: Int = 2;\nfn main() -> Int { 1 }"::String<256>);
   let f = recognize_str("mod Main\nfn f() -> Int { 1 }\nfn f() -> Int { 2 }\nfn main() -> Int { 1 }"::String<256>);
   Assert::check(c.err == 9, "two consts of one name name the duplicate law");
   Assert::check(f.err == 9, "two fns of one name name the duplicate law");
}

test fn a_const_and_a_fn_share_one_visibility_set() -> Unit {
   let o = recognize_str("mod Main\nconst v: Int = 1;\nfn v() -> Int { 1 }\nfn main() -> Int { 1 }"::String<256>);
   Assert::check(o.err == 9, "one name means one meaning, whatever declares it");
}

test fn a_parameter_may_not_repeat_a_declared_name() -> Unit {
   let o = recognize_str("mod Main\nconst v: Int = 1;\nfn f(v: Int) -> Int { v }\nfn main() -> Int { f(2) }"::String<256>);
   Assert::check(o.err == 9, "a parameter shadowing a const names the duplicate law");
}

test fn a_let_may_not_repeat_a_parameter_name() -> Unit {
   let o = recognize_str("mod Main\nfn f(x: Int) -> Int { let x = 1; x }\nfn main() -> Int { f(2) }"::String<256>);
   Assert::check(o.err == 9, "a let shadowing a parameter names the duplicate law");
}

// The registry is BORN holding every scalar leaf, so a declaration that
// spells one is a second spelling of a name that already has a row — the
// duplicate law, reached from every declaring position. Both directions:
// each clash is paired with the neighbour spelling that only differs in not
// being a leaf's, and that neighbour runs to its number.
test fn a_declaration_may_not_respell_a_scalar_leaf() -> Unit {
   let c = recognize_str("mod Main\nconst Int: Int = 1;\nfn main() -> Int { 42 }"::String<256>);
   let ok_c = recognize_str("mod Main\nconst Ints: Int = 1;\nfn main() -> Int { 42 }"::String<256>);
   let f = recognize_str("mod Main\nfn bit() -> Int { 1 }\nfn main() -> Int { 42 }"::String<256>);
   let ok_f = recognize_str("mod Main\nfn bits() -> Int { 1 }\nfn main() -> Int { 42 }"::String<256>);
   Assert::check(c.err == 9, "a const named `Int` is a second spelling of the i64 row");
   Assert::check(ok_c.ok && (ok_c.value == 42), "`Ints` is nobody's row, so it takes one");
   Assert::check(f.err == 9, "a fn named `bit` is a second spelling of the bit row");
   Assert::check(ok_f.ok && (ok_f.value == 42), "`bits` is nobody's row either");
}

test fn a_binding_may_not_respell_a_scalar_leaf_either() -> Unit {
   let l = recognize_str("mod Main\nfn main() -> Int { let Char = 42; Char }"::String<256>);
   let ok_l = recognize_str("mod Main\nfn main() -> Int { let Chars = 42; Chars }"::String<256>);
   let p = recognize_str("mod Main\nfn f(byte: Int) -> Int { byte }\nfn main() -> Int { f(42) }"::String<256>);
   let ok_p = recognize_str("mod Main\nfn f(bytes: Int) -> Int { bytes }\nfn main() -> Int { f(42) }"::String<256>);
   Assert::check(l.err == 9, "a let named `Char` is a second spelling of the Char row");
   Assert::check(ok_l.ok && (ok_l.value == 42), "`Chars` binds and folds");
   Assert::check(p.err == 9, "a parameter named `byte` is a second spelling of the byte row");
   Assert::check(ok_p.ok && (ok_p.value == 42), "`bytes` binds and folds");
}

test fn the_const_envelope_is_eight_declarations() -> Unit {
   let o = recognize_str("mod Main\nconst A: Int = 1;\nconst B: Int = 1;\nconst C: Int = 1;\nconst D: Int = 1;\nconst E: Int = 1;\nconst F: Int = 1;\nconst G: Int = 1;\nconst H: Int = 1;\nconst I: Int = 1;\nfn main() -> Int { 1 }"::String<256>);
   Assert::check(o.err == 7, "a ninth const names the const-count law");
}

test fn a_u8_const_carries_its_declared_width() -> Unit {
   let o = recognize_str("mod Main\nconst E: u8 = 300;\nfn main() -> Int { (E)::Int }"::String<256>);
   Assert::check(o.err == 3, "300 does not fit the declared u8");
}

// The declaration is where a width judges: a const initializer is the value
// world, and its intermediates are free in the i64 word (probe-pinned).
test fn a_u8_initializer_fits_at_its_declaration_not_at_every_step() -> Unit {
   let o = recognize_str("mod Main\nconst E: u8 = (200 + 100) - 250;\nfn main() -> Int { (E)::Int }"::String<256>);
   Assert::check(o.ok, "an intermediate past the declared width is not the declared value");
   Assert::check(o.value == 50, "the initializer's own number is what the width judges");
}

test fn every_roster_type_is_a_declarable_const_width() -> Unit {
   let signed = recognize_str("mod Main\nconst A: Int = 1;\nconst B: i8 = 1;\nconst C: i16 = 1;\nconst D: i32 = 1;\nconst E: i64 = 1;\nconst F: u8 = 1;\nconst G: u16 = 1;\nconst H: u32 = 1;\nfn main() -> Int { 1 }"::String<256>);
   let rest = recognize_str("mod Main\nconst B: byte = 1;\nconst C: Size = 1;\nconst D: bit = 1;\nconst E: Bool = true;\nconst F: Char = 'x';\nfn main() -> Int { 1 }"::String<256>);
   Assert::check(signed.ok && (signed.value == 1), "the integer half of the roster declares");
   Assert::check(rest.ok && (rest.value == 1), "the rest of the roster declares");
}

test fn a_declared_width_fits_both_directions() -> Unit {
   let i8_at = recognize_str("mod Main\nconst X: i8 = 127;\nfn main() -> Int { 7 }"::String<256>);
   let i8_past = recognize_str("mod Main\nconst X: i8 = 128;\nfn main() -> Int { 7 }"::String<256>);
   let bit_at = recognize_str("mod Main\nconst X: bit = 1;\nfn main() -> Int { 7 }"::String<256>);
   let bit_past = recognize_str("mod Main\nconst X: bit = 2;\nfn main() -> Int { 7 }"::String<256>);
   let u16_at = recognize_str("mod Main\nconst X: u16 = 65535;\nfn main() -> Int { 7 }"::String<256>);
   let u16_past = recognize_str("mod Main\nconst X: u16 = 65536;\nfn main() -> Int { 7 }"::String<256>);
   Assert::check(i8_at.ok && (i8_past.err == 3), "127 is i8's last number, 128 is not one");
   Assert::check(bit_at.ok && (bit_past.err == 3), "a bit is the number 0 or 1, nothing else");
   Assert::check(u16_at.ok && (u16_past.err == 3), "65535 is u16's last number, 65536 is not one");
}

test fn the_alias_spellings_declare_the_same_width() -> Unit {
   let both = recognize_str("mod Main\nconst A: Size = 65535;\nconst B: u16 = 65535;\nfn main() -> Int { 7 }"::String<256>);
   let past = recognize_str("mod Main\nconst A: Size = 65536;\nfn main() -> Int { 7 }"::String<256>);
   let wide = recognize_str("mod Main\nconst A: i64 = 42;\nfn main() -> Int { A }"::String<256>);
   Assert::check(both.ok, "Size and u16 are two spellings of one width");
   Assert::check(past.err == 3, "the alias carries that width's fit");
   Assert::check(wide.ok && (wide.value == 42), "i64 is Int's spelling: the bare name is the exit width");
}

test fn a_cross_type_reference_fits_at_the_declaring_site() -> Unit {
   let fits = recognize_str("mod Main\nconst A: Int = 4;\nconst B: u8 = A;\nfn main() -> Int { (B)::Int }"::String<256>);
   let past = recognize_str("mod Main\nconst A: Int = 300;\nconst B: u8 = A;\nfn main() -> Int { (B)::Int }"::String<256>);
   Assert::check(fits.ok && (fits.value == 4), "a number crosses the class and fits where it is declared");
   Assert::check(past.err == 3, "300 is not one of the declaring u8's numbers");
}

test fn mixed_width_consts_fold_in_one_word() -> Unit {
   let o = recognize_str("mod Main\nconst A: i16 = 40;\nconst B: u8 = 2;\nconst C: i16 = A + B;\nfn main() -> Int { (C)::Int }"::String<256>);
   Assert::check(o.ok, "the number class is one arithmetic, not one per width");
   Assert::check(o.value == 42, "the mixed sum folds to the program's number");
}

test fn the_widening_reads_every_number_class_const() -> Unit {
   let narrow = recognize_str("mod Main\nconst A: i16 = 42;\nfn main() -> Int { (A)::Int }"::String<256>);
   let small = recognize_str("mod Main\nconst A: byte = 42;\nfn main() -> Int { (A)::Int }"::String<256>);
   let bare = recognize_str("mod Main\nconst A: i16 = 42;\nfn main() -> Int { A }"::String<256>);
   Assert::check(narrow.ok && (narrow.value == 42), "an i16 const widens to the exit width");
   Assert::check(small.ok && (small.value == 42), "a byte const widens to the exit width");
   Assert::check(bare.err == 1, "a non-Int const still needs the explicit widening");
}

test fn the_unobservable_types_do_not_widen_to_the_exit() -> Unit {
   let truth = recognize_str("mod Main\nconst A: Bool = true;\nfn main() -> Int { (A)::Int }"::String<256>);
   let one = recognize_str("mod Main\nconst A: bit = 1;\nfn main() -> Int { (A)::Int }"::String<256>);
   let letter = recognize_str("mod Main\nconst A: Char = 'x';\nfn main() -> Int { (A)::Int }"::String<256>);
   Assert::check(truth.err == 1, "a Bool is not a number the exit renders");
   Assert::check(one.err == 1, "a bit is a number of its own width, not of Int's");
   Assert::check(letter.err == 1, "a Char is not a number the exit renders");
}

test fn the_unobservable_types_still_fold_beside_the_number() -> Unit {
   let o = recognize_str("mod Main\nconst A: Bool = true;\nconst B: bit = 1;\nconst C: Char = 'z';\nconst D: Int = 42;\nfn main() -> Int { D }"::String<256>);
   Assert::check(o.ok, "a folded-but-unobservable const is still a lawful declaration");
   Assert::check(o.value == 42, "the program's number is the integer one");
}

test fn an_initializer_of_the_wrong_class_is_a_shape_error() -> Unit {
   let bit_truth = recognize_str("mod Main\nconst X: bit = true;\nfn main() -> Int { 7 }"::String<256>);
   let bool_number = recognize_str("mod Main\nconst X: Bool = 1;\nfn main() -> Int { 7 }"::String<256>);
   let char_number = recognize_str("mod Main\nconst X: Char = 65;\nfn main() -> Int { 7 }"::String<256>);
   Assert::check(bit_truth.err == 1, "a bit is a number, not a truth value");
   Assert::check(bool_number.err == 1, "a Bool is true or false, not a number");
   Assert::check(char_number.err == 1, "a Char is a character literal, never its code");
}

test fn a_char_holds_exactly_one_character() -> Unit {
   let o = recognize_str("mod Main\nconst X: Char = 'ab';\nfn main() -> Int { 7 }"::String<256>);
   Assert::check(!o.ok, "two characters are not one Char");
   Assert::check(o.err == 1, "the refusal names the shape law");
}

test fn a_word_no_scalar_wears_is_a_shape_error() -> Unit {
   let float = recognize_str("mod Main\nconst X: f32 = 1;\nfn main() -> Int { 7 }"::String<256>);
   let unknown = recognize_str("mod Main\nconst X: Nope = 1;\nfn main() -> Int { 7 }"::String<256>);
   let struck = recognize_str("mod Main\nconst X: u64 = 1;\nfn main() -> Int { 7 }"::String<256>);
   Assert::check(float.err == 1, "the float class is no ascription of this shape");
   Assert::check(unknown.err == 1, "a spelling no scalar wears is not a width");
   Assert::check(struck.err == 1, "u64 is struck: half a range under a whole name is under-cover (Law 4)");
}

test fn an_uncalled_body_is_judged_by_shape_alone() -> Unit {
   let o = recognize_str("mod Main\nfn dead() -> Int { 1 / 0 }\nfn main() -> Int { 42 }"::String<256>);
   Assert::check(o.ok && (o.value == 42), "a fn's value laws judge at its calls; no call, no fold — the bootstrap's own verdict, probe-pinned");
   let called = recognize_str("mod Main\nfn boom() -> Int { 1 / 0 }\nfn main() -> Int { boom() }"::String<256>);
   Assert::check(called.err == 4, "the same body called IS folded, and its zero divisor refuses");
}

test fn a_zero_divisor_is_refused() -> Unit {
   let d = recognize_str("mod Main\nfn main() -> Int { 1 / 0 }"::String<256>);
   let m = recognize_str("mod Main\nfn main() -> Int { 1 % 0 }"::String<256>);
   Assert::check(d.err == 4, "division by zero names the divisor law");
   Assert::check(m.err == 4, "remainder by zero names the divisor law");
}

test fn an_int_overflow_is_refused() -> Unit {
   let o = recognize_str("mod Main\nfn main() -> Int { 9223372036854775807 + 1 }"::String<256>);
   Assert::check(o.err == 5, "the sum past Int's width names the overflow law");
}

test fn a_literal_past_ints_width_is_refused() -> Unit {
   let o = recognize_str("mod Main\nfn main() -> Int { 99999999999999999999 }"::String<256>);
   Assert::check(o.err == 5, "a twenty-digit literal does not fit Int");
}

test fn the_target_program_folds_to_its_one_number() -> Unit {
   let o = recognize_str("mod Main\n\nconst EXIT_CODE: u8 = 42;\n\nfn sum(x:Int, y:Int) -> Int { x + y }\n\nfn main() -> Int {\n   let n = sum(10, 12);\n   n + (EXIT_CODE)::Int\n}\n"::String<256>);
   Assert::check(o.ok, "the target program is the accepted shape");
   Assert::check(o.value == 64, "consts, params, a let and a call fold to one number");
}

test fn a_fn_folds_through_its_parameters() -> Unit {
   let o = recognize_str("mod Main\nfn twice(x: Int) -> Int { x * 2 }\nfn main() -> Int { twice(21) }"::String<256>);
   Assert::check(o.ok, "a helper fn is the accepted shape");
   Assert::check(o.value == 42, "the argument folds into the body");
}

test fn a_fn_may_call_one_declared_later() -> Unit {
   let o = recognize_str("mod Main\nfn main() -> Int { later() }\nfn later() -> Int { 42 }"::String<256>);
   Assert::check(o.ok, "declaration order is not call order");
   Assert::check(o.value == 42, "the forward call folds");
}

test fn a_call_matches_its_declared_arity() -> Unit {
   let o = recognize_str("mod Main\nfn f(x: Int) -> Int { x }\nfn main() -> Int { f(1, 2) }"::String<256>);
   Assert::check(o.err == 11, "two arguments for one parameter names the arity law");
}

test fn a_call_to_no_declaration_is_a_shape_error() -> Unit {
   let o = recognize_str("mod Main\nfn main() -> Int { g(1) }"::String<256>);
   Assert::check(o.err == 1, "an unknown name is not the accepted shape");
}

test fn the_fn_envelope_is_eight_declarations() -> Unit {
   let o = recognize_str("mod Main\nfn a() -> Int { 1 }\nfn b() -> Int { 1 }\nfn c() -> Int { 1 }\nfn d() -> Int { 1 }\nfn e() -> Int { 1 }\nfn g() -> Int { 1 }\nfn h() -> Int { 1 }\nfn i() -> Int { 1 }\nfn main() -> Int { 1 }"::String<256>);
   Assert::check(o.err == 12, "a ninth fn names the fn-count law");
}

test fn the_parameter_envelope_is_four() -> Unit {
   let o = recognize_str("mod Main\nfn f(a: Int, b: Int, c: Int, d: Int, e: Int) -> Int { 1 }\nfn main() -> Int { 1 }"::String<256>);
   Assert::check(o.err == 13, "a fifth parameter names the parameter-count law");
}

test fn the_let_envelope_is_four() -> Unit {
   let o = recognize_str("mod Main\nfn main() -> Int { let a = 1; let b = 1; let c = 1; let d = 1; let e = 1; 42 }"::String<256>);
   Assert::check(o.err == 14, "a fifth let names the let-count law");
}

test fn a_call_chain_folds_to_the_depth_envelope() -> Unit {
   let o = recognize_str("mod Main\nfn f7() -> Int { 42 }\nfn f6() -> Int { f7() }\nfn f5() -> Int { f6() }\nfn f4() -> Int { f5() }\nfn f3() -> Int { f4() }\nfn f2() -> Int { f3() }\nfn f1() -> Int { f2() }\nfn main() -> Int { f1() }"::String<256>);
   Assert::check(o.ok, "eight frames is the call envelope");
   Assert::check(o.value == 42, "the whole chain folds to one number");
}

test fn a_recursive_fn_is_refused() -> Unit {
   let o = recognize_str("mod Main\nfn f() -> Int { f() }\nfn main() -> Int { f() }"::String<256>);
   Assert::check(o.err == 10, "an unbounded chain names the call-depth law");
}

// ── the pipeline before main's body ───────────────────────────────────────

test fn the_pipeline_stops_at_mains_body_and_names_where_it_starts() -> Unit {
   let p = prepare_str("mod Main\nfn main() -> Int { 42 }"::String<256>);
   Assert::check(p.err == 0, "the canonical program passes every law before the body");
   Assert::check(p.sec == Bytes::str_len("mod Main"::String), "the decl section starts after the module head");
   Assert::check(p.body == Bytes::str_len("mod Main\nfn main() -> Int {"::String), "the body starts after main's open brace");
}

// The refusal ORDER is the pipeline's, and `recognize` is that pipeline plus
// the body fold: on every program the pipeline refuses, the two agree.
test fn the_pipeline_and_the_recognizer_name_the_same_law() -> Unit {
   let shape = "mod Other\nfn main() -> Int { 42 }"::String<256>;
   let dup = "mod Main\nconst A: Int = 1;\nconst A: Int = 2;\nfn main() -> Int { 1 }"::String<256>;
   let cycle = "mod Main\nconst A: Int = B;\nconst B: Int = A;\nfn main() -> Int { 1 }"::String<256>;
   Assert::check((prepare_str(shape).err == 1) && (recognize_str(shape).err == 1), "a wrong module head is the shape law, both ways");
   Assert::check((prepare_str(dup).err == 9) && (recognize_str(dup).err == 9), "a repeated name is the duplicate law, both ways");
   Assert::check((prepare_str(cycle).err == 6) && (recognize_str(cycle).err == 6), "a const cycle is the cycle law, both ways");
   Assert::check(prepare_str(dup).body == (0 - 1), "a refused pipeline carries no position");
}

// ── the input idiom: a shape the fold refuses ─────────────────────────────
// The two verdicts SPLIT here, and the split is the whole point: the
// pipeline accepts the idiom's shape, and the fold refuses its runtime
// constructs with err 1 — the law until Gen compiles them.

test fn the_input_idiom_is_a_shape_whose_value_the_fold_refuses() -> Unit {
   let s = "mod Main\nconst K: Int = 4;\nfn main() -> Int { let b = Floor::mmap((K)::usize); let r = Region { offset: b, size: (K)::usize }; let n = Floor::read_bytes(0, r, K); Floor::munmap(b, (K)::usize); n }"::String<256>;
   Assert::check(prepare_str(s).err == 0, "the carve, the plex, the read and the release are the accepted shape");
   Assert::check(recognize_str(s).err == 1, "and no number of them folds: the fold refuses every runtime construct");
}

test fn the_floor_width_is_not_the_exit_width() -> Unit {
   let exit = recognize_str("mod Main\nconst K: u8 = 42;\nfn main() -> Int { (K)::Int }"::String<256>);
   let floor = recognize_str("mod Main\nconst K: u8 = 42;\nfn main() -> Int { (K)::usize }"::String<256>);
   Assert::check(exit.ok && (exit.value == 42), "`Int` is the ascription the fold computes");
   Assert::check(floor.err == 1, "`usize` names the Floor's width, which no exit immediate wears");
}

test fn a_second_release_statement_is_not_the_bodys_shape() -> Unit {
   let one = "mod Main\nfn main() -> Int { let b = 1; Floor::munmap(b, b); 42 }"::String<256>;
   let two = "mod Main\nfn main() -> Int { let b = 1; Floor::munmap(b, b); Floor::munmap(b, b); 42 }"::String<256>;
   Assert::check(prepare_str(one).err == 0, "one release stands between the lets and the tail");
   Assert::check(prepare_str(two).err == 1, "a second one is not the shape: the `;` is left where the brace was expected");
}

// ── the plex: the record declaration, its literal and its field paths ─────
// The compiled subset learns the plex. Every cell below asserts from both
// sides: the accepting spelling beside the neighbouring one that refuses.

test fn a_record_declaration_and_its_literal_fold_to_one_number() -> Unit {
   let o = recognize_str("mod Main\nrecord Point { x: Int, y: Int }\nfn main() -> Int { let p = Point { x: 40, y: 2 }; p.x + p.y }"::String<256>);
   let free = recognize_str("mod Main\nrecord Point { x: Int, y: Int }\nfn main() -> Int { let p = Point { y: 2, x: 40 }; p.x + p.y }"::String<256>);
   Assert::check(o.ok && (o.value == 42), "a record decl, its literal and two field reads fold to one number");
   Assert::check(free.ok && (free.value == 42),
      "field ORDER in a literal is free — a field is named, not positioned (the bootstrap's own law, probed)");
}

test fn a_record_literal_covers_its_declaration_exactly() -> Unit {
   let under = recognize_str("mod Main\nrecord Point { x: Int, y: Int }\nfn main() -> Int { let p = Point { x: 42 }; p.x }"::String<256>);
   let over = recognize_str("mod Main\nrecord Point { x: Int }\nfn main() -> Int { let p = Point { x: 42, y: 1 }; p.x }"::String<256>);
   let twice = recognize_str("mod Main\nrecord Point { x: Int, y: Int }\nfn main() -> Int { let p = Point { x: 42, x: 1 }; p.x }"::String<256>);
   let exact = recognize_str("mod Main\nrecord Point { x: Int }\nfn main() -> Int { let p = Point { x: 42 }; p.x }"::String<256>);
   Assert::check(under.err == 1, "a field the literal does not spell is under-cover");
   Assert::check(over.err == 1, "a field the declaration does not carry is over-cover — as wrong as under (Law 4)");
   Assert::check(twice.err == 9, "one field spelled twice names the duplicate law");
   Assert::check(exact.ok && (exact.value == 42), "exactly once, each, is the shape");
}

test fn a_record_is_not_one_number() -> Unit {
   let bare = recognize_str("mod Main\nrecord Point { x: Int }\nfn main() -> Int { let p = Point { x: 42 }; p }"::String<256>);
   let unknown = recognize_str("mod Main\nrecord Point { x: Int }\nfn main() -> Int { let p = Point { x: 42 }; p.z }"::String<256>);
   let leaf = recognize_str("mod Main\nfn main() -> Int { let n = 42; n.x }"::String<256>);
   Assert::check(bare.err == 1, "a bare record name stands in no number position");
   Assert::check(unknown.err == 1, "a field the record does not declare is not a field");
   Assert::check(leaf.err == 1, "a number has no fields either");
}

test fn nested_records_compose_the_one_layout_law() -> Unit {
   let o = recognize_str("mod Main\nrecord Address { Street: Int }\nrecord Person { Home: Address, Age: Int }\nfn main() -> Int { let q = Person { Home: Address { Street: 40 }, Age: 2 }; q.Home.Street + q.Age }"::String<256>);
   let stop = recognize_str("mod Main\nrecord Address { Street: Int }\nrecord Person { Home: Address }\nfn main() -> Int { let q = Person { Home: Address { Street: 42 } }; q.Home }"::String<256>);
   let past = recognize_str("mod Main\nrecord Address { Street: Int }\nrecord Person { Home: Address }\nfn main() -> Int { let q = Person { Home: Address { Street: 42 } }; q.Home.Street.x }"::String<256>);
   Assert::check(o.ok && (o.value == 42), "a chained path reaches the Int leaf through the nested literal");
   Assert::check(stop.err == 1, "a path that stops on a record is no number either");
   Assert::check(past.err == 1, "and an Int leaf has no field to descend into");
}

test fn a_field_type_is_int_or_a_record_already_registered() -> Unit {
   let scalar = recognize_str("mod Main\nrecord Point { x: u8 }\nfn main() -> Int { 42 }"::String<256>);
   let self_ref = recognize_str("mod Main\nrecord Point { x: Point }\nfn main() -> Int { 42 }"::String<256>);
   let forward = recognize_str("mod Main\nrecord Person { Home: Address }\nrecord Address { Street: Int }\nfn main() -> Int { 42 }"::String<256>);
   let ordered = recognize_str("mod Main\nrecord Address { Street: Int }\nrecord Person { Home: Address }\nfn main() -> Int { 42 }"::String<256>);
   Assert::check(scalar.err == 1, "the field roster is `Int` and the records: every other spelling refuses");
   Assert::check(self_ref.err == 1, "a record containing itself has no size to compute (Law 1)");
   Assert::check(forward.err == 1, "a forward reference is refused by the same order rule");
   Assert::check(ordered.ok && (ordered.value == 42), "declared first, used after — the order rule IS the acyclicity");
}

test fn a_record_name_is_a_row_of_the_one_registry() -> Unit {
   let leaf = recognize_str("mod Main\nrecord Int { x: Int }\nfn main() -> Int { 42 }"::String<256>);
   let twice = recognize_str("mod Main\nrecord P { x: Int }\nrecord P { y: Int }\nfn main() -> Int { 42 }"::String<256>);
   let mixed = recognize_str("mod Main\nrecord P { x: Int }\nconst P: Int = 1;\nfn main() -> Int { 42 }"::String<256>);
   let fields = recognize_str("mod Main\nrecord P { x: Int, x: Int }\nfn main() -> Int { 42 }"::String<256>);
   Assert::check(leaf.err == 9, "a record named `Int` is a second spelling of the i64 row");
   Assert::check(twice.err == 9, "two records of one name name the duplicate law");
   Assert::check(mixed.err == 9, "a record and a const share the one visibility set");
   Assert::check(fields.err == 9, "a field name is unique inside its own record");
}

test fn the_record_and_field_envelopes_are_each_four() -> Unit {
   let four_r = recognize_str("mod Main\nrecord A { x: Int }\nrecord B { x: Int }\nrecord C { x: Int }\nrecord D { x: Int }\nfn main() -> Int { 42 }"::String<256>);
   let five_r = recognize_str("mod Main\nrecord A { x: Int }\nrecord B { x: Int }\nrecord C { x: Int }\nrecord D { x: Int }\nrecord E { x: Int }\nfn main() -> Int { 42 }"::String<256>);
   let four_f = recognize_str("mod Main\nrecord A { a: Int, b: Int, c: Int, d: Int }\nfn main() -> Int { 42 }"::String<256>);
   let five_f = recognize_str("mod Main\nrecord A { a: Int, b: Int, c: Int, d: Int, e: Int }\nfn main() -> Int { 42 }"::String<256>);
   let none = recognize_str("mod Main\nrecord A { }\nfn main() -> Int { 42 }"::String<256>);
   Assert::check(four_r.ok && (four_r.value == 42), "four records is the envelope");
   Assert::check(five_r.err == 16, "a fifth record names the record-count law");
   Assert::check(four_f.ok && (four_f.value == 42), "four fields is the envelope");
   Assert::check(five_f.err == 17, "a fifth field names the field-count law");
   Assert::check(none.err == 1, "a plex with no field has no width, so it is no record");
}

test fn a_record_binding_is_a_binding_of_the_one_visibility_set() -> Unit {
   let shadow = recognize_str("mod Main\nrecord P { x: Int }\nconst v: Int = 1;\nfn main() -> Int { let v = P { x: 42 }; 42 }"::String<256>);
   let leaf = recognize_str("mod Main\nrecord P { x: Int }\nfn main() -> Int { let Char = P { x: 42 }; Char.x }"::String<256>);
   let free = recognize_str("mod Main\nrecord P { x: Int }\nfn main() -> Int { let q = P { x: 42 }; q.x }"::String<256>);
   Assert::check(shadow.err == 9, "a record-valued let shadowing a const names the duplicate law");
   Assert::check(leaf.err == 9, "and one respelling a scalar leaf does too");
   Assert::check(free.ok && (free.value == 42), "an ordinary name binds and its field reads");
}

// The mutation spellings are RUNTIME constructs: the pure path folds one
// number from source (Law 1) and a store is not a number, so both refuse
// here with the shape verdict the skip's superset is decided against. The
// carve path is where they lower (Gen.ck), and these are the cells that keep
// the two paths from drifting into two grammars (Law 2).
test fn the_pure_path_refuses_the_mutation_spellings() -> Unit {
   let binder = recognize_str("mod Main\nrecord W { a: Int, b: Int }\nfn main() -> Int {\nlet mut w: W = W { a: 2, b: 40 };\nw.a + w.b\n}\n"::String<256>);
   Assert::check(!binder.ok, "a mutable local is no constant this path computes");
   Assert::check(binder.err == 1, "and its refusal is the shape verdict, one fact (Law 2)");
   let store = recognize_str("mod Main\nrecord W { a: Int, b: Int }\nfn main() -> Int {\nlet w = W { a: 2, b: 40 };\nw.a with mut 1;\nw.a + w.b\n}\n"::String<256>);
   Assert::check(store.err == 1, "a store statement is refused even over an immutable binding");
   let pure = recognize_str("mod Main\nrecord W { a: Int, b: Int }\nfn main() -> Int {\nlet w = W { a: 2, b: 40 };\nw.a + w.b\n}\n"::String<256>);
   Assert::check(pure.ok && (pure.value == 42), "and the same record without either still folds to 42");
}

// ── the list: the binder folds and the index reads it ─────────────────────
// The compiled subset learns the list. The pipeline accepts the list
// spellings — an annotated binder, a literal, an index path in a value
// position and as a store target — and the fold computes a number from every
// one of them that is not a MUTATION: a store is a runtime construct and no
// number this path computes, exactly as the record store is. Every cell below
// asserts from both sides.

test fn the_shape_pass_walks_a_list_and_the_fold_reads_it() -> Unit {
   let read = "mod Main\nfn main() -> Int { let xs: List<Int, 4> = [40, 2]; xs[0] + xs[1] }"::String<256>;
   let plex = "mod Main\nrecord P { a: Int }\nfn main() -> Int { let ns: List<P, 2> = [P { a: 40 }, P { a: 2 }]; ns[0].a + ns[1].a }"::String<256>;
   Assert::check(prepare_str(read).err == 0, "the annotated binder, the literal and two index atoms are the accepted shape");
   Assert::check(recognize_str(read).ok && (recognize_str(read).value == 42),
      "and the fold reads every element WHERE IT STANDS: two index atoms, one number");
   Assert::check(prepare_str(plex).err == 0, "a record element composes both projections in one path");
   Assert::check(recognize_str(plex).ok && (recognize_str(plex).value == 42),
      "and that path folds too — the index reaches the element, the field word reaches its leaf");
}

// The mutation spellings' law over the list, the record pair's one axis over:
// the SKIP admits them and the fold computes no number from either, because
// each names memory and this path computes no memory (Law 1).
test fn the_pure_path_refuses_the_list_mutation_spellings() -> Unit {
   let binder = "mod Main\nfn main() -> Int { let mut xs: List<Int, 4> = [40, 2]; xs[0] + xs[1] }"::String<256>;
   let store = "mod Main\nfn main() -> Int { let xs: List<Int, 4> = [40, 2]; xs[0] with mut 3; xs[0] }"::String<256>;
   Assert::check((prepare_str(binder).err == 0) && (recognize_str(binder).err == 1),
      "a mutable list local is no constant this path computes");
   Assert::check((prepare_str(store).err == 0) && (recognize_str(store).err == 1),
      "and a store aimed at an index is refused with the one fact the record store is refused with (Law 2)");
}

test fn a_list_literal_covers_its_bound_from_below_and_never_from_above() -> Unit {
   let exact = recognize_str("mod Main\nfn main() -> Int { let xs: List<Int, 2> = [40, 2]; xs[0] + xs[1] }"::String<256>);
   let short = recognize_str("mod Main\nfn main() -> Int { let xs: List<Int, 8> = [40, 2]; xs[0] + xs[1] }"::String<256>);
   let empty = recognize_str("mod Main\nfn main() -> Int { let xs: List<Int, 4> = []; xs[0] + 42 }"::String<256>);
   let over = recognize_str("mod Main\nfn main() -> Int { let xs: List<Int, 2> = [40, 2, 0]; xs[0] + xs[1] }"::String<256>);
   Assert::check(exact.ok && (exact.value == 42), "a literal at its bound is the shape");
   Assert::check(short.ok && (short.value == 42), "a literal SHORTER than its bound is too — the bound is a maximum, never a length");
   Assert::check(empty.ok && (empty.value == 42), "and one that writes nothing at all still reserves the bound");
   Assert::check(over.err == 1, "a literal LONGER than its bound fits no reservation — over-cover is as wrong as under (Law 4)");
}

// Every index the bound admits is a number this fold computes, and one it
// does not admit is the shared envelope row — the carve's and the byte
// read's own (err 15), because it is the same fact and a diagnostic carries
// one (Law 2).
test fn the_reservation_the_bound_names_is_laid_whole() -> Unit {
   let gap = recognize_str("mod Main\nfn main() -> Int { let xs: List<Int, 8> = [40, 2]; (xs[0] + xs[1]) + xs[5] }"::String<256>);
   let last = recognize_str("mod Main\nfn main() -> Int { let xs: List<Int, 4> = [42]; xs[0] + xs[3] }"::String<256>);
   let past = recognize_str("mod Main\nfn main() -> Int { let xs: List<Int, 4> = [42, 0, 0, 0]; xs[4] }"::String<256>);
   let below = recognize_str("mod Main\nfn main() -> Int { let xs: List<Int, 4> = [42, 0, 0, 0]; xs[0 - 1] }"::String<256>);
   Assert::check(gap.ok && (gap.value == 42), "an index inside the bound the literal never wrote is ZERO, not a refusal");
   Assert::check(last.ok && (last.value == 42), "the last slot the bound reserves is one of them");
   Assert::check(past.err == 15, "and the first index past the bound stands outside its declared envelope");
   Assert::check(below.err == 15, "as does one below it — the envelope is exact in both directions (Law 4)");
}

// The index is a number the compiler computes from source (Law 1): a folded
// expression is an index, and a value this path cannot compute is no index
// at all.
test fn an_index_is_a_number_the_compiler_computes() -> Unit {
   let named = recognize_str("mod Main\nconst K: Int = 1;\nfn main() -> Int { let xs: List<Int, 4> = [40, 2]; xs[0] + xs[K] }"::String<256>);
   let sum = recognize_str("mod Main\nfn main() -> Int { let xs: List<Int, 4> = [40, 2]; xs[1 - 1] + xs[0 + 1] }"::String<256>);
   let plex = recognize_str("mod Main\nrecord P { a: Int }\nfn main() -> Int { let p = P { a: 1 }; let xs: List<Int, 4> = [40, 2]; xs[p] }"::String<256>);
   Assert::check(named.ok && (named.value == 42), "a const's number is an index");
   Assert::check(sum.ok && (sum.value == 42), "and so is any expression that folds to one");
   Assert::check(plex.err == 1, "a record is not one number, so it names no element either");
}

test fn a_list_is_not_one_number() -> Unit {
   let bare = recognize_str("mod Main\nfn main() -> Int { let xs: List<Int, 4> = [42]; xs }"::String<256>);
   let leaf = recognize_str("mod Main\nfn main() -> Int { let xs: List<Int, 4> = [42]; xs[0].a }"::String<256>);
   let stop = recognize_str("mod Main\nrecord P { a: Int }\nfn main() -> Int { let ns: List<P, 2> = [P { a: 42 }]; ns[0] }"::String<256>);
   let field = recognize_str("mod Main\nfn main() -> Int { let xs: List<Int, 4> = [42]; xs.a }"::String<256>);
   let number = recognize_str("mod Main\nfn main() -> Int { let n = 42; n[0] }"::String<256>);
   let plex = recognize_str("mod Main\nrecord P { a: Int }\nfn main() -> Int { let p = P { a: 42 }; p[0] }"::String<256>);
   Assert::check(bare.err == 1, "a bare list name stands in no number position, exactly as a bare record name does");
   Assert::check(leaf.err == 1, "an Int element has no field to descend into");
   Assert::check(stop.err == 1, "and a path that stops on a record element is no number either");
   Assert::check(field.err == 1, "a list has no field word: its projection is the index");
   Assert::check(number.err == 1, "a number has no element");
   Assert::check(plex.err == 1, "and a record has no index — one projection per row kind, and no second (Law 2)");
}

// A record element the literal never wrote is zero in every leaf, and its
// path is read against the DECLARATION — the same walk, the same law, with
// the literal absent.
test fn an_unwritten_record_element_is_zero_in_every_leaf() -> Unit {
   let gap = recognize_str("mod Main\nrecord P { a: Int, b: Int }\nfn main() -> Int { let ns: List<P, 4> = [P { a: 42, b: 1 }]; ns[0].a + ns[2].b }"::String<256>);
   let unknown = recognize_str("mod Main\nrecord P { a: Int, b: Int }\nfn main() -> Int { let ns: List<P, 4> = [P { a: 42, b: 1 }]; ns[2].z }"::String<256>);
   let nested = recognize_str("mod Main\nrecord A { s: Int }\nrecord P { h: A }\nfn main() -> Int { let ns: List<P, 4> = [P { h: A { s: 42 } }]; ns[0].h.s + ns[3].h.s }"::String<256>);
   Assert::check(gap.ok && (gap.value == 42), "the unwritten element's leaf is the zero the reservation carries");
   Assert::check(unknown.err == 1, "a field that record does not declare is still not a field — the DECLARATION is what checks it");
   Assert::check(nested.ok && (nested.value == 42), "and the zero composes through the nested layout exactly as a written value does");
}

// A binder's annotation names its declared type whatever that type is: the
// value meets it AT the declaration, both directions (Law 4), which is
// `eval_const_init`'s own law read over a binding. No per-type arm: the list
// is one roster and the scalars are the other, and nothing else is a type.
test fn an_annotated_binder_meets_its_declared_type() -> Unit {
   let int = recognize_str("mod Main\nfn main() -> Int { let x: Int = 41; x + 1 }"::String<256>);
   let narrow = recognize_str("mod Main\nfn main() -> Int { let x: u8 = 42; x }"::String<256>);
   let past = recognize_str("mod Main\nfn main() -> Int { let x: u8 = 300; 42 }"::String<256>);
   let truth = recognize_str("mod Main\nfn main() -> Int { let b: Bool = true; 42 }"::String<256>);
   let nope = recognize_str("mod Main\nfn main() -> Int { let x: Nope = 42; x }"::String<256>);
   Assert::check(int.ok && (int.value == 42), "an annotated Int binder folds exactly as the unannotated one does");
   Assert::check(narrow.ok && (narrow.value == 42), "and a narrower width folds at ITS declared width");
   Assert::check(past.err == 3, "a value outside that width is refused at the declaration, never at an intermediate");
   Assert::check(truth.err == 1, "a class that is not a NUMBER has no reader in a body — the class never crosses");
   Assert::check(nope.err == 1, "and a spelling no roster carries is no type at all");
}

test fn a_list_bound_names_its_own_law_in_the_shape_pass() -> Unit {
   let zero = "mod Main\nfn main() -> Int { let xs: List<Int, 0> = [1]; 42 }"::String<256>;
   let over = "mod Main\nfn main() -> Int { let xs: List<Int, 17> = [1]; 42 }"::String<256>;
   let edge = "mod Main\nfn main() -> Int { let xs: List<Int, 16> = [1]; 42 }"::String<256>;
   let unknown = "mod Main\nfn main() -> Int { let xs: List<Nope, 4> = [1]; 42 }"::String<256>;
   Assert::check((prepare_str(zero).err == 20) && (recognize_str(zero).err == 20),
      "a reservation of no elements has no width, and the pipeline and the recognizer say so alike");
   Assert::check(prepare_str(over).err == 20, "a bound past the envelope has no row to stand in (Law 1)");
   Assert::check(prepare_str(edge).err == 0, "sixteen is the envelope, and an envelope is accepted at its edge");
   Assert::check(recognize_str(unknown).err == 1,
      "and an element name no row spells is the shape refusal — the ELEMENT law reads a table, so it is no part of this grammar");
}

// ── the fn boundary: a list crosses as its own row ────────────────────────
// A parameter's declared type is `Int` or a list type spelling — one
// roster, the binder's own two walks — and an argument that is a list
// binding crosses as its row and where its literal stands, both numbers the
// compiler already computed. The callee then reads the elements exactly
// where the caller's literal spelled them.

test fn a_list_crosses_the_fn_boundary_as_its_own_row() -> Unit {
   let ints = recognize_str("mod Main\nfn head2(xs: List<Int, 4>) -> Int { xs[0] + xs[1] }\nfn main() -> Int { let xs: List<Int, 4> = [40, 2, 0, 0]; head2(xs) }"::String<256>);
   let plex = recognize_str("mod Main\nrecord P { a: Int }\nfn head(ns: List<P, 2>) -> Int { ns[0].a + ns[1].a }\nfn main() -> Int { let ns: List<P, 2> = [P { a: 40 }, P { a: 2 }]; head(ns) }"::String<256>);
   let gap = recognize_str("mod Main\nfn tail(xs: List<Int, 8>) -> Int { xs[5] + xs[1] }\nfn main() -> Int { let xs: List<Int, 8> = [40, 2]; tail(xs) + xs[0] }"::String<256>);
   Assert::check(ints.ok && (ints.value == 42), "the corpus shape: the binding crosses and the callee reads its elements");
   Assert::check(plex.ok && (plex.value == 42), "a record element crosses whole — the index and the field word compose in the callee");
   Assert::check(gap.ok && (gap.value == 42), "the bound's zeros cross with it, and the caller still holds the binding after the call");
}

// The boundary is exact both directions (Law 4), and the arity law carries
// its one fact apart from it (Law 2).
test fn a_parameter_and_its_argument_agree_both_directions() -> Unit {
   let list_to_int = recognize_str("mod Main\nfn f(k: Int) -> Int { k }\nfn main() -> Int { let xs: List<Int, 4> = [42]; f(xs) }"::String<256>);
   let int_to_list = recognize_str("mod Main\nfn f(xs: List<Int, 4>) -> Int { xs[0] }\nfn main() -> Int { f(3) }"::String<256>);
   let narrower = recognize_str("mod Main\nfn f(xs: List<Int, 4>) -> Int { xs[0] }\nfn main() -> Int { let xs: List<Int, 8> = [42]; f(xs) }"::String<256>);
   let arity = recognize_str("mod Main\nfn f(xs: List<Int, 4>) -> Int { xs[0] }\nfn main() -> Int { let xs: List<Int, 4> = [42]; f(xs, 1) }"::String<256>);
   Assert::check(list_to_int.err == 1, "a list into a NUMBER parameter is the standing type refusal: a list is not one number");
   Assert::check(int_to_list.err == 1, "a number into a LIST parameter is the same law, the other direction (Law 4)");
   Assert::check(narrower.err == 1, "and List<Int, 8> is not List<Int, 4>: the row IS the identity, exact both ways");
   Assert::check(arity.err == 11, "a second argument names the arity law alone — one diagnostic, one fact (Law 2)");
}

test fn a_parameters_list_bound_meets_the_binders_own_envelope() -> Unit {
   let zero = "mod Main\nfn f(xs: List<Int, 0>) -> Int { 42 }\nfn main() -> Int { 42 }"::String<256>;
   let over = "mod Main\nfn f(xs: List<Int, 17>) -> Int { 42 }\nfn main() -> Int { 42 }"::String<256>;
   let edge = "mod Main\nfn f(xs: List<Int, 16>) -> Int { 42 }\nfn main() -> Int { 42 }"::String<256>;
   let unknown = "mod Main\nfn f(xs: List<Nope, 4>) -> Int { 42 }\nfn main() -> Int { 42 }"::String<256>;
   Assert::check((prepare_str(zero).err == 20) && (recognize_str(zero).err == 20),
      "a parameter's bound of nothing names the bound law, in the pipeline and the recognizer alike");
   Assert::check(prepare_str(over).err == 20,
      "and one past the envelope does too — the binder's own law, no second spelling (Law 2)");
   Assert::check(prepare_str(edge).err == 0, "sixteen is the envelope, accepted at its edge");
   Assert::check(recognize_str(unknown).err == 1,
      "an element name no row spells refuses at registration — the signature's grammar carries no table either");
}
