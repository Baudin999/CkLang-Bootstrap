mod Gen

// The code generator's PIPELINE — the INPUT vertical. The law lives in
// Gen.ckh; this file is its machine: the carve recognizer, the declaration
// enumeration, the measure and layout laws, and check-measure-write-seal.
// The walk each of those drives is Lower.ck — Eval's output stated as IR
// rows, where every decision lives (plan.md §6) — and `Ir::flush` is the
// decision-free byte walk on the far side of that seam. The arrow runs one
// way: Gen references Lower, Lower references Gen for nothing.
//
// The three modes this file sets up over Lower's one walk:
//    check   ck=true,  wr=false   value laws, per-call-site, recurses callees
//    count   ck=false, wr=false   sizes, slot counts, temp high-water
//    write   ck=false, wr=true    rows; a jump's span is the Σ its arm's own
//                                 rows state, read off the stream
//
// The error table is the shared one (Eval.ckh); this vertical added row 15 —
// a carve, read length or byte index outside its declared envelope, the row
// a LIST index outside its declared bound now shares — and row 18: a fifth
// `PATH with mut <expr>;` statement.

// ── the carve — the one recognizer MAX_CARVE bounds ──────────────────────
// The pin and the release stand with the walk that reads them (Lower.ckh);
// these two read this module's own envelope const, so they stand here.

// Whether main's body opens with the carve spelling at all — the fork
// between the pure path and the input path.
fn has_carve(src: Region, len: Int, body: Int) -> Bool {
   let t = Lexer::next_token(src, len, body);
   if Lexer::kind_code(t.kind) != 128 { false }
   else {
      let nm = Lexer::next_token(src, len, t.span.end);
      if Lexer::kind_code(nm.kind) != 1 { false }
      else {
         let pe = Expect::kind(src, len, nm.span.end, 59);
         Lower::qual_at(src, len, pe, "Floor"::String, "mmap"::String) >= 0
      }
   }
}

fn carve_at(src: Region, len: Int, tb: Table, body: Int) -> Carve {
   let t0 = Expect::kind(src, len, body, 128);
   let b = Lexer::next_token(src, len, t0);
   let pe = Expect::kind(src, len, b.span.end, 59);
   let pm = Lower::qual_at(src, len, pe, "Floor"::String, "mmap"::String);
   let pl = Expect::kind(src, len, pm, 42);
   if pl < 0 { Lower::carve_err(1) }
   else {
      let k1 = Lower::usize_pin(src, len, tb, pl);
      if k1.err != 0 { Lower::carve_err(k1.err) }
      else {
         let pr = Expect::kind(src, len, k1.after, 43);
         let ps = Expect::kind(src, len, pr, 52);
         let t1 = Expect::kind(src, len, ps, 128);
         let r = Lexer::next_token(src, len, t1);
         let pe2 = Expect::kind(src, len, r.span.end, 59);
         let pg = Expect::word(src, len, pe2, "Region"::String);
         let pb = Expect::kind(src, len, pg, 40);
         let po = Expect::word(src, len, pb, "offset"::String);
         let pc = Expect::kind(src, len, po, 51);
         let bt = Lexer::next_token(src, len, pc);
         let pcm = Expect::kind(src, len, bt.span.end, 53);
         let pz = Expect::word(src, len, pcm, "size"::String);
         let pc2 = Expect::kind(src, len, pz, 51);
         if pc2 < 0 { Lower::carve_err(1) }
         else {
            let k2 = Lower::usize_pin(src, len, tb, pc2);
            if k2.err != 0 { Lower::carve_err(k2.err) }
            else {
               let pbr = Expect::kind(src, len, k2.after, 41);
               let ps2 = Expect::kind(src, len, pbr, 52);
               if ps2 < 0 { Lower::carve_err(1) }
               else if Lexer::kind_code(b.kind) != 1 { Lower::carve_err(1) }
               else if Lexer::kind_code(r.kind) != 1 { Lower::carve_err(1) }
               else if !Token::span_eq(src, bt.span.start, bt.span.end, b.span.start, b.span.end) { Lower::carve_err(1) }
               else if !Token::span_eq(src, k2.name.start, k2.name.end, k1.name.start, k1.name.end) { Lower::carve_err(1) }
               else if (k1.value < 1) || (k1.value > MAX_CARVE) { Lower::carve_err(15) }
               else { Carve { err: 0, base: b.span, reg: r.span, kname: k1.name, k: k1.value, after: ps2 } }
            }
         }
      }
   }
}

// ── declaration enumeration — the source region is the fn table too ───────

record FnAt { found: Bool, name: Span }

// The i-th fn declaration's name, in source order, by re-walking the
// declarations — main is one of them. rec<20>: the declaration envelope
// (Table::MAX_CONSTS + Table::MAX_FNS + Table::MAX_RECORDS), the same
// pigeonhole as Recognize's own walks — NOT Table::MAX_ROWS, which counts
// the list instantiations no declaration spells and no walk over the source
// can reach. The bound itself is a literal because `rec<N>` reads an
// integer token, never a const path.
fn nth_fn(src: Region, len: Int, sec: Int, i: Int) -> FnAt = nth_fn_from(src, len, sec, i, 0)

fn rec<20> nth_fn_from(src: Region, len: Int, pos: Int, i: Int, seen: Int) -> FnAt {
   if seen > 20 { FnAt { found: false, name: Lower::nil_sp() } }
   else {
      let d = Recognize::next_decl(src, len, pos);
      if d.kind == 0 { FnAt { found: false, name: Lower::nil_sp() } }
      else if (d.kind == 2) && (i == 0) { FnAt { found: true, name: d.name.span } }
      else if d.kind == 2 { nth_fn_from(src, len, d.after, i - 1, seen + 1) }
      else { nth_fn_from(src, len, d.after, i, seen + 1) }
   }
}

fn is_main_fn(src: Region, sp: Span) -> Bool {
   let t = Token { kind: TokenKind::Ident, span: sp };
   Token::word_is(src, t, "main"::String)
}

// Main's whole body: the carve re-parsed (never remembered), its two
// bindings, then the lets. The carve lets ARE two of the four (the let
// envelope counts every let, Recognize's own walk included).
fn gen_main_walk(src: Region, len: Int, cx: GCx, body: Int) -> GOut {
   let cv = carve_at(src, len, cx.tb, body);
   if cv.err != 0 { Lower::gerr(cv.err) }
   else {
      let fr0 = Lower::gbind(Lower::gbind(Lower::gempty(), cv.base, 2, 0, 0 - 1, 0, 0), cv.reg, 3, cv.k, 0 - 1, 0, 0);
      Lower::gen_main_lets(src, len, cv.after, Lower::gwith(cx, fr0), 0, 2, cv)
   }
}

record Meas { err: Int, ts: Int, ns: Int, w: Int }

// One helper fn's measure: text size, slot count, frame words — the count
// walk of its body under a params-only frame.
fn measure_fn(src: Region, len: Int, sec: Int, tb: Table, k: Int, out: Region, ir: Region, name: Span) -> Meas {
   let fr = Eval::fn_ref(src, len, tb, name);
   if fr.bad || !fr.found { Meas { err: 1, ts: 0, ns: 0, w: 0 } }
   else {
      let cx = Lower::gcx_of(sec, tb, k, false, false, out, ir, 0, 0, Lower::params_frame(fr.ps), Lower::lay_zero());
      let g = Lower::gen_lets_at(src, len, fr.body, cx, 0, 0);
      if g.err != 0 { Meas { err: g.err, ts: 0, ns: 0, w: 0 } }
      else { Meas { err: 0, ts: g.at, ns: g.rl, w: g.rl + g.tmax } }
   }
}

// One layout row. `rs` is the REACHED SET the pipeline's one check walk
// already stated — bit i is declaration i, transitively reached by a runtime
// call from main. Main itself is excluded by name, not by reach: a program
// that calls main names main's bit, and main's row is the zeros the layout
// formulas spell for it.
fn lay_row(src: Region, len: Int, sec: Int, tb: Table, k: Int, out: Region, ir: Region, rs: Int, i: Int) -> LayFn {
   let f = nth_fn(src, len, sec, i);
   if !f.found { LayFn { em: false, w: 0, ns: 0, ts: 0 } }
   else if is_main_fn(src, f.name) { LayFn { em: false, w: 0, ns: 0, ts: 0 } }
   else if !Lower::reach_has(rs, i) { LayFn { em: false, w: 0, ns: 0, ts: 0 } }
   else {
      let m = measure_fn(src, len, sec, tb, k, out, ir, f.name);
      LayFn { em: true, w: m.w, ns: m.ns, ts: m.ts }
   }
}

fn build_lay(src: Region, len: Int, sec: Int, tb: Table, body: Int, k: Int, out: Region, ir: Region, rs: Int) -> Lay {
   let cm = Lower::gcx_of(sec, tb, k, false, false, out, ir, 0, 0, Lower::gempty(), Lower::lay_zero());
   let gm = gen_main_walk(src, len, cm, body);
   let r0 = lay_row(src, len, sec, tb, k, out, ir, rs, 0);
   let r1 = lay_row(src, len, sec, tb, k, out, ir, rs, 1);
   let r2 = lay_row(src, len, sec, tb, k, out, ir, rs, 2);
   let r3 = lay_row(src, len, sec, tb, k, out, ir, rs, 3);
   let r4 = lay_row(src, len, sec, tb, k, out, ir, rs, 4);
   let r5 = lay_row(src, len, sec, tb, k, out, ir, rs, 5);
   let r6 = lay_row(src, len, sec, tb, k, out, ir, rs, 6);
   let r7 = lay_row(src, len, sec, tb, k, out, ir, rs, 7);
   Lay {
      tmain: gm.at, wmain: gm.rl + gm.tmax, nsm: gm.rl,
      e0: r0.em, w0: r0.w, n0: r0.ns, t0: r0.ts,
      e1: r1.em, w1: r1.w, n1: r1.ns, t1: r1.ts,
      e2: r2.em, w2: r2.w, n2: r2.ns, t2: r2.ts,
      e3: r3.em, w3: r3.w, n3: r3.ns, t3: r3.ts,
      e4: r4.em, w4: r4.w, n4: r4.ns, t4: r4.ts,
      e5: r5.em, w5: r5.w, n5: r5.ns, t5: r5.ts,
      e6: r6.em, w6: r6.w, n6: r6.ns, t6: r6.ts,
      e7: r7.em, w7: r7.w, n7: r7.ns, t7: r7.ts,
   }
}

// Every emitted fn's body, in declaration order, ret-terminated. rec<8>:
// the fn envelope, Table::MAX_FNS — a literal only because `rec<N>` reads
// an integer token.
fn rec<8> write_fns(src: Region, len: Int, sec: Int, tb: Table, k: Int, out: Region, ir: Region, ly: Lay, i: Int, at: Int) -> Int {
   if i >= Table::MAX_FNS { at }
   else {
      let f = nth_fn(src, len, sec, i);
      if !f.found { at }
      else if !Lower::lay_em(ly, i) { write_fns(src, len, sec, tb, k, out, ir, ly, i + 1, at) }
      else {
         let fr = Eval::fn_ref(src, len, tb, f.name);
         let cx = Lower::gcx_of(sec, tb, k, false, true, out, ir, Lower::fb_of(ly, k, i), Lower::lay_ns(ly, i), Lower::params_frame(fr.ps), ly);
         let g = Lower::gen_lets_at(src, len, fr.body, cx, at, 0);
         let at2 = Lower::e_ret(cx, g.at);
         write_fns(src, len, sec, tb, k, out, ir, ly, i + 1, at2)
      }
   }
}

fn gen_err(e: Int) -> GenRes = GenRes { err: e, size: 0 }

// The exit law over the check verdict: a folded tail is the old exact law;
// a runtime tail's whole interval must sit inside the exit's 0..=255 —
// proven, or refused as 2, never masked (Law 4).
fn exit_ok(g: GOut) -> Bool {
   if g.folded { (g.value >= 0) && (g.value <= 255) }
   else { (g.lo >= 0) && (g.hi <= 255) }
}

fn compile(src: Region, len: Int, elf: Region, ir: Region) -> GenRes {
   let p = Recognize::prepare(src, len);
   if p.err != 0 { gen_err(p.err) }
   else if !has_carve(src, len, p.body) {
      let o = Recognize::recognize(src, len);
      if !o.ok { gen_err(o.err) }
      else { GenRes { err: 0, size: Elf::emit_exit_elf(elf, o.value) } }
   }
   else {
      let cv = carve_at(src, len, p.tb, p.body);
      if cv.err != 0 { gen_err(cv.err) }
      else {
         let ckx = Lower::gcx_of(p.sec, p.tb, cv.k, true, false, elf, ir, 0, 0, Lower::gempty(), Lower::lay_zero());
         let g = gen_main_walk(src, len, ckx, p.body);
         if g.err != 0 { gen_err(g.err) }
         else if !exit_ok(g) { gen_err(2) }
         else {
            let ly = build_lay(src, len, p.sec, p.tb, p.body, cv.k, elf, ir, g.reach);
            // The write phase states the program as ROWS, then lays it as
            // bytes ONCE (plan.md §6). The stream is born empty here — one
            // birth per compile, so a second compile into a second region
            // stands on the same stream and states the same totals.
            Ir::reset(ir);
            let wx = Lower::gcx_of(p.sec, p.tb, cv.k, false, true, elf, ir, cv.k, ly.nsm, Lower::gempty(), ly);
            let w = gen_main_walk(src, len, wx, p.body);
            let at1 = Lower::e_exit(wx, w.at);
            write_fns(src, len, p.sec, p.tb, cv.k, elf, ir, ly, 0, at1);
            // The text size is the STREAM's own number — Σ `size_of` over
            // exactly the rows the write walk stood — read here, never
            // re-derived from the layout or from the walk's running `at`
            // (Law 2: one declaration per length).
            let text = Ir::totals(ir).text;
            // The ONE decision-free walk: the rows in the order the walk
            // appended them, from the image's text field, and nothing else
            // in this compiler writes a text byte. It ends exactly at
            // TEXT_OFF2 + text — `the_stream_totals_are_the_declared_text`
            // holds the two against each other, both directions (Law 4).
            Ir::flush(ir, elf, Elf::TEXT_OFF2);
            let sealed = Elf::emit_input_headers(elf, text, Lower::plex_of(ly, cv.k));
            GenRes { err: 0, size: sealed + text }
         }
      }
   }
}

// ── tests — the machine's word (Law 3) ────────────────────────────────────
// Each test carves its ELF scratch from ONE reservation and releases it —
// the Elf.ck discipline at the code generator's scale. A program is a String
// literal read exactly as the driver reads a file: through the two rep words
// Recognize::recognize_str reads.

// One image's field. ELF_MAX is 983239 bytes (Elf::TEXT_OFF2 176 +
// TEXT_MAX 983063 = 15·65536 + 15 + 8·1);
// this is the round envelope over it, so `compile` never writes past a
// test's carve, whatever the program.
const ELF_SCRATCH: usize = 2097152;

// Two fields from ONE reservation — what the count/write agreement needs:
// the same program compiled into two disjoint regions.
const ELF_PAIR: usize = 4194304;

// The instruction stream's field, READ OFF Ir's own envelope rather than
// respelled (Law 2). A cell carves it behind the image field(s) from the
// SAME reservation the image came from, exactly as the driver's plex carves
// it behind the ELF field. One stream serves two compilations: `compile` is
// its one birth, so the second run stands on the stream the first one left
// and states its own totals over it.
// It is an `Int` cast at each carve — the two fields beside it are `usize`
// literals, and the bootstrap folds `(K)::usize` at a use position but not
// in a `const … : usize =` initializer (probed 2026-08-16, E0760: the test
// body does not lower). The cast idiom is the driver's own (Main.ck).
const IR_FIELD: Int = Ir::IR_MAX;

fn gsrc(s: String<512>) -> Region = Region { offset: s.value.position, size: s.value.len }

fn compile_str(s: String<512>, elf: Region, ir: Region) -> GenRes = compile(gsrc(s), s.value.len::Int, elf, ir)

// The carve alone, past the pipeline that hands it a decl section and a body.
fn carve_str(s: String<512>) -> Carve {
   let r = gsrc(s);
   let n = s.value.len::Int;
   let p = Recognize::prepare(r, n);
   carve_at(r, n, p.tb, p.body)
}

// The image's own little-endian reading — a test reads the field the kernel
// reads, never the number the emitter was handed.
fn u32_at(r: Region, at: Int) -> Int =
   (Bytes::at(r, at)::Int + (256 * Bytes::at(r, at + 1)::Int))
      + ((65536 * Bytes::at(r, at + 2)::Int) + (16777216 * Bytes::at(r, at + 3)::Int))

fn u64_at(r: Region, at: Int) -> Int = u32_at(r, at) + (4294967296 * u32_at(r, at + 4))

// The two compilations of one program, and the byte just past the declared
// size: a sentinel that survives proves nothing was written the size did not
// declare (Law 4, the over-cover direction).
record Agree { e1: Int, e2: Int, s1: Int, s2: Int, same: Bool, sealed: Bool }

fn compile_twice(s: String<512>, a: Region, b: Region, ir: Region) -> Agree {
   let g1 = compile_str(s, a, ir);
   Bytes::put(b, g1.size, 171::u8);          // 0xab, past what the first run declared
   let g2 = compile_str(s, b, ir);
   Agree {
      e1: g1.err, e2: g2.err, s1: g1.size, s2: g2.size,
      same: Bytes::byte_eq(a, b, g1.size),
      sealed: Bytes::at(b, g1.size) == 171::u8,
   }
}

test fn the_pure_path_is_still_the_fixed_exit_record() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let g = compile_str("mod Main\nfn main() -> Int { 42 }"::String<512>, r, ir);
   Assert::check(g.err == 0, "the degenerate resident compiles");
   Assert::check(g.size == 132, "the folded image is exactly 132 bytes");
   Assert::check(g.size == Elf::FILE_SIZE, "132 is the emitter's own constant");
   Assert::check(Bytes::at(r, 0) == 127::u8, "magic byte 0 is 0x7f");
   Assert::check(Bytes::at(r, 1) == 69::u8, "magic byte 1 is E");
   Assert::check(Bytes::at(r, 2) == 76::u8, "magic byte 2 is L");
   Assert::check(Bytes::at(r, 3) == 70::u8, "magic byte 3 is F");
   Assert::check((u32_at(r, 56) % 65536) == 1, "e_phnum is 1 — no plex to reserve");
   Assert::check(u64_at(r, 24) == 4194424, "the entry is 0x400078, the folded image's");
   Assert::check(Bytes::at(r, 120) == 191::u8, "text opens with mov edi");
   Assert::check(Bytes::at(r, 121) == 42::u8, "the 42 stands at byte 121");
   Assert::check(Bytes::at(r, 130) == 15::u8, "text closes with syscall 0f");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

test fn the_carve_parses_and_its_own_laws_refuse() -> Unit {
   let ok = carve_str("mod Main\nconst K: Int = 8;\nfn scale(x: Int) -> Int { x * 2 + 1 }\nfn main() -> Int {\nlet base = Floor::mmap((K)::usize);\nlet buf = Region { offset: base, size: (K)::usize };\nlet n = Floor::read_bytes(0, buf, K);\nlet b = (Bytes::at(buf, 0))::Int;\nFloor::munmap(base, (K)::usize);\nif n < 1 { 255 } else { scale(b % 20) }\n}\n"::String<512>);
   Assert::check(ok.err == 0, "the smoke program's carve parses");
   Assert::check(ok.k == 8, "the carve reserves the const's eight bytes");
   let two = carve_str("mod Main\nconst K: Int = 8;\nconst J: Int = 8;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet r = Region { offset: a, size: (J)::usize };\n1\n}\n"::String<512>);
   Assert::check(two.err == 1, "two names for one number is not the carve");
   let zero = carve_str("mod Main\nconst K: Int = 0;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet r = Region { offset: a, size: (K)::usize };\n1\n}\n"::String<512>);
   Assert::check(zero.err == 15, "a carve of nothing is outside the envelope");
   let past = carve_str("mod Main\nconst K: Int = 65537;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet r = Region { offset: a, size: (K)::usize };\n1\n}\n"::String<512>);
   Assert::check(past.err == 15, "a carve past MAX_CARVE is refused, not clamped");
   Assert::check(MAX_CARVE == 65536, "the envelope has one declaration");
}

test fn a_folded_tail_still_walks_the_input_path() -> Unit {
   let base = Floor::mmap(ELF_PAIR + (IR_FIELD)::usize);
   let inp = Region { offset: base, size: ELF_SCRATCH };
   let pure = Region { offset: base + ELF_SCRATCH, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_PAIR, size: (IR_FIELD)::usize };
   let g = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet r = Region { offset: a, size: (K)::usize };\nlet n = Floor::read_bytes(0, r, K);\n7\n}\n"::String<512>, inp, ir);
   Assert::check(g.err == 0, "a read with a folded tail compiles");
   Assert::check((u32_at(inp, 56) % 65536) == 2, "the input image carries two segments");
   // read (42) + n's slot store (8) + the folded tail's immediate (10) = 60,
   // then the exit epilogue (15): a text of 75 past the 176 header bytes.
   Assert::check(g.size == 251, "the read is emitted and the tail is one immediate");
   Assert::check(g.size == (Elf::TEXT_OFF2 + 75), "the text is what the walk counted");
   Assert::check(u64_at(inp, 160) == 16, "the plex is the carve plus n's one slot");
   let p = compile_str("mod Main\nfn main() -> Int { 7 }"::String<512>, pure, ir);
   Assert::check(p.err == 0, "the same number without a carve still folds");
   Assert::check(p.size == 132, "a pure program keeps the fixed record");
   Assert::check((u32_at(pure, 56) % 65536) == 1, "a pure program gains no segment");
   Floor::munmap(base, ELF_PAIR + (IR_FIELD)::usize);
}

test fn the_exit_law_reads_the_interval_a_branch_refines() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let raw = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet q = Region { offset: a, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nn\n}\n"::String<512>, r, ir);
   Assert::check(raw.err == 2, "the kernel's -4095..len does not fit the exit");
   let guarded = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet q = Region { offset: a, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nif n < 1 { 0 } else { n }\n}\n"::String<512>, r, ir);
   Assert::check(guarded.err == 0, "the refinement makes the exit provable");
   Assert::check((u32_at(r, 56) % 65536) == 2, "the guarded program is an input image");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

test fn the_value_laws_refuse_what_the_intervals_cannot_prove() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let div = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet q = Region { offset: a, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet b = (Bytes::at(q, 0))::Int;\nif n < 1 { 0 } else { 8 / (b - 1) }\n}\n"::String<512>, r, ir);
   Assert::check(div.err == 4, "a divisor whose interval spans zero is refused");
   let idx = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet q = Region { offset: a, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet b = (Bytes::at(q, 8))::Int;\nif n < 1 { 0 } else { b % 7 }\n}\n"::String<512>, r, ir);
   Assert::check(idx.err == 15, "a byte index past the carve leaves its envelope");
   let ln = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet q = Region { offset: a, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, 9);\nif n < 1 { 0 } else { 1 }\n}\n"::String<512>, r, ir);
   Assert::check(ln.err == 15, "a read longer than the carve leaves its envelope");
   let fd = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet q = Region { offset: a, size: (K)::usize };\nlet n = Floor::read_bytes(1, q, K);\nif n < 1 { 0 } else { 1 }\n}\n"::String<512>, r, ir);
   Assert::check(fd.err == 1, "stdin is the one readable fd of the emitted world");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

test fn count_and_write_agree_byte_for_byte() -> Unit {
   let base = Floor::mmap(ELF_PAIR + (IR_FIELD)::usize);
   let a = Region { offset: base, size: ELF_SCRATCH };
   let b = Region { offset: base + ELF_SCRATCH, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_PAIR, size: (IR_FIELD)::usize };
   let chain = compile_twice("mod Main\nconst K: Int = 8;\nfn g(x: Int) -> Int { x + 1 }\nfn f(x: Int) -> Int { g(x) * 2 }\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif n < 1 { 0 } else { f(c % 9) }\n}\n"::String<512>, a, b, ir);
   Assert::check(chain.e1 == 0, "the call chain compiles");
   Assert::check(chain.e2 == 0, "the call chain compiles the second time");
   Assert::check(chain.s1 == chain.s2, "the call chain declares one size");
   Assert::check(chain.same, "the call chain's image is byte-identical");
   Assert::check(chain.sealed, "no byte reaches past the call chain's size");
   let branch = compile_twice("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif n < 1 { 9 } else if c < 5 { 1 } else { 2 }\n}\n"::String<512>, a, b, ir);
   Assert::check(branch.e1 == 0, "the runtime choice compiles");
   Assert::check(branch.s1 == branch.s2, "the runtime choice declares one size");
   Assert::check(branch.same, "the runtime choice's image is byte-identical");
   Assert::check(branch.sealed, "no byte reaches past the runtime choice's size");
   let shortc = compile_twice("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif (n > 0) && (c < 200) { 3 } else { 4 }\n}\n"::String<512>, a, b, ir);
   Assert::check(shortc.e1 == 0, "the short circuit compiles");
   Assert::check(shortc.s1 == shortc.s2, "the short circuit declares one size");
   Assert::check(shortc.same, "the short circuit's image is byte-identical");
   Assert::check(shortc.sealed, "no byte reaches past the short circuit's size");
   Floor::munmap(base, ELF_PAIR + (IR_FIELD)::usize);
}

// The reached set, from both sides. ONE check walk states which declarations
// a runtime call from main reaches, transitively, and the layout carries
// exactly those: the chain main → f → g puts BOTH helpers in the image, and a
// fourth declaration nothing calls — standing between them in declaration
// order, so it also has to be SKIPPED by the frame and text prefix sums —
// moves neither a byte of text nor a word of the plex.
test fn the_reached_set_is_exactly_what_the_layout_carries() -> Unit {
   let base = Floor::mmap(ELF_PAIR + (IR_FIELD)::usize);
   let a = Region { offset: base, size: ELF_SCRATCH };
   let b = Region { offset: base + ELF_SCRATCH, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_PAIR, size: (IR_FIELD)::usize };
   let chain = compile_str("mod Main\nconst K: Int = 8;\nfn g(x: Int) -> Int { x + 1 }\nfn f(x: Int) -> Int { g(x) * 2 }\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif n < 1 { 0 } else { f(c % 9) }\n}\n"::String<512>, a, ir);
   Assert::check(chain.err == 0, "main reaches f directly and g through it");
   let dead = compile_str("mod Main\nconst K: Int = 8;\nfn g(x: Int) -> Int { x + 1 }\nfn u(x: Int) -> Int { x + 7 }\nfn f(x: Int) -> Int { g(x) * 2 }\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif n < 1 { 0 } else { f(c % 9) }\n}\n"::String<512>, b, ir);
   Assert::check(dead.err == 0, "the same program plus a declaration nothing calls compiles");
   Assert::check(dead.size == chain.size, "a fn no runtime call reaches emits no byte of text");
   Assert::check(u64_at(b, 160) == u64_at(a, 160), "and occupies no word of the plex");
   Assert::check(Bytes::byte_eq(a, b, chain.size), "the two images are the same bytes — the unreached fn is not in the program");
   Floor::munmap(base, ELF_PAIR + (IR_FIELD)::usize);
}

// The seam's own law (plan.md §5, §6): the stream states the text size —
// Σ `size_of` over the rows the write walk appended — and that number IS the
// number the layout declared and the number the byte walk ends at. Three
// spellings of one length, held against each other in both directions, over
// a program carrying every shape the seam has to survive: an emitted fn, a
// runtime branch, a short circuit, and the read the input path exists for.
test fn the_stream_totals_are_the_declared_text() -> Unit {
   let base = Floor::mmap(ELF_PAIR + (IR_FIELD)::usize);
   let a = Region { offset: base, size: ELF_SCRATCH };
   let b = Region { offset: base + ELF_SCRATCH, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_PAIR, size: (IR_FIELD)::usize };
   let g = compile_str("mod Main\nconst K: Int = 8;\nfn f(x: Int) -> Int { x + 1 }\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif (n > 0) && (c < 200) { f(c % 9) } else { 0 }\n}\n"::String<512>, a, ir);
   Assert::check(g.err == 0, "the fn, the branch, the short circuit and the read compile as one program");
   let t = Ir::totals(ir);
   Assert::check(t.n > 0, "the write walk stood rows in the stream");
   Assert::check(t.steps > 0, "and the same rows carry the program's STEP cost (Law 6)");
   // The layout's declared text is exactly what stands behind the headers:
   // `compile` returns TEXT_OFF2 + text, so the image states the layout's
   // number and the stream states the same one.
   Assert::check(t.text == (g.size - Elf::TEXT_OFF2), "the stream's text is the layout's text");
   Assert::check((Elf::TEXT_OFF2 + t.text) == g.size, "and the image is that text behind the headers — the other direction");
   // The byte walk's own end: the same rows laid again, into a second field,
   // finish exactly where the total said they would before a byte moved.
   let end = Ir::flush(ir, b, Elf::TEXT_OFF2);
   Assert::check(end == (Elf::TEXT_OFF2 + t.text), "flush ends where the stream declared it would");
   Assert::check(end == g.size, "which is the image's own size — three spellings, one length");
   // And re-laying is re-laying: the second walk over the same rows put the
   // same bytes down, so the pipeline's single flush is the whole image's
   // text and nothing else wrote one (Law 3).
   Assert::check(Bytes::at(b, Elf::TEXT_OFF2) == Bytes::at(a, Elf::TEXT_OFF2), "the text opens with the byte it opened with");
   Assert::check(Bytes::at(b, g.size - 1) == Bytes::at(a, g.size - 1), "and closes with the byte it closed with");
   Floor::munmap(base, ELF_PAIR + (IR_FIELD)::usize);
}

test fn the_plex_is_the_carve_and_every_emitted_frame() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let g = compile_str("mod Main\nconst K: Int = 8;\nfn scale(x: Int) -> Int { x * 2 + 1 }\nfn main() -> Int {\nlet base = Floor::mmap((K)::usize);\nlet buf = Region { offset: base, size: (K)::usize };\nlet n = Floor::read_bytes(0, buf, K);\nlet b = (Bytes::at(buf, 0))::Int;\nFloor::munmap(base, (K)::usize);\nif n < 1 { 255 } else { scale(b % 20) }\n}\n"::String<512>, r, ir);
   Assert::check(g.err == 0, "the smoke program compiles");
   // The derivation, by the walk's own rules (Gen.ckh: words = params +
   // rlets + temps). main: `base` and `buf` are the carve's address and its
   // region — kinds 2 and 3, no memory; `n` and `b` are runtime lets, 2
   // slots. Its temps: `n < 1` parks the left operand in temp 0 while the
   // folded 1 runs, and `b % 20` parks `b` in temp 0 — high-water 1. So
   // words(main) = 0 + 2 + 1 = 3. scale: one param `x`, 1 slot; `x * 2`
   // parks x in temp 0 and `(x * 2) + 1` parks the product in temp 0 —
   // high-water 1. So words(scale) = 1 + 0 + 1 = 2. Two frames, one carve:
   //    plex = 8 + 8*(3 + 2) = 48.
   Assert::check(u64_at(r, 160) == 48, "the plex is the carve plus five words");
   Assert::check(u64_at(r, 160) == (8 + (8 * 5)), "48 is the sigma law, spelled");
   Assert::check(u64_at(r, 136) == Elf::DATA_VADDR, "the plex loads where the code addresses");
   Assert::check(u64_at(r, 152) == 0, "the plex carries no file bytes");
   Assert::check(u64_at(r, 96) == g.size, "p_filesz is the size compile returned");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

test fn the_densest_text_stays_inside_the_envelope() -> Unit {
   let base = Floor::mmap(ELF_PAIR + (IR_FIELD)::usize);
   let a = Region { offset: base, size: ELF_SCRATCH };
   let b = Region { offset: base + ELF_SCRATCH, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_PAIR, size: (IR_FIELD)::usize };
   let five = "mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif n < 1 { 0 } else { ((((c%9)%8)%7)%6)%5 }\n}\n"::String<512>;
   let six = "mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif n < 1 { 0 } else { (((((c%9)%8)%7)%6)%5)%4 }\n}\n"::String<512>;
   // The same chain plus the two links Gen.ckh's envelope names, each two
   // source bytes long and each over a RUNTIME leaf: the add `+n`, then the
   // remainder `%n` on top of it. `n` is the read's own count, which the
   // guard `n < 1` refines to 1..8 in this arm — a divisor proven non-zero
   // at compile time, never checked at run time.
   let plus = "mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif n < 1 { 0 } else { ((((c%9)%8)%7)%6)%5+n }\n}\n"::String<512>;
   let rem = "mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif n < 1 { 0 } else { ((((c%9)%8)%7)%6)%5+n%n }\n}\n"::String<512>;
   let g5 = compile_str(five, a, ir);
   let g6 = compile_str(six, b, ir);
   Assert::check(g5.err == 0, "the dense chain compiles");
   Assert::check(g6.err == 0, "one link denser still compiles");
   let n5 = five.value.len::Int;
   let n6 = six.value.len::Int;
   Assert::check((g5.size - Elf::TEXT_OFF2) <= (C_TEXT * n5), "the text obeys C_TEXT over the whole source");
   Assert::check((g6.size - Elf::TEXT_OFF2) <= (C_TEXT * n6), "the denser text obeys it too");
   Assert::check(g5.size <= ELF_MAX, "the image sits inside the compiler's own field");
   // One more parenthesised remainder link over a FOLDED right operand:
   // park + immediate + unpark + the remainder, exactly — declared == actual
   // in both directions, so a cheaper OR a costlier encoder turns this red.
   Assert::check((g6.size - g5.size) == (((Emit::ABS_SIZE + Emit::IMM_SIZE) + Emit::ABS_SIZE) + Emit::DIV_REM_SIZE), "one folded link is park + immediate + unpark + remainder");
   let gp = compile_str(plus, a, ir);
   let gr = compile_str(rem, b, ir);
   Assert::check(gp.err == 0, "the add link over a runtime leaf compiles");
   Assert::check(gr.err == 0, "the remainder link over a runtime leaf compiles");
   let np = plus.value.len::Int;
   let nr = rem.value.len::Int;
   // The two links the header names, measured: park + the leaf's load + the
   // swap + unpark + the op — 30 bytes for the add, 35 for the remainder,
   // each over the same two source bytes.
   Assert::check((gp.size - g5.size) == ((((Emit::ABS_SIZE + Emit::ABS_SIZE) + Emit::ALU_SIZE) + Emit::ABS_SIZE) + Emit::ALU_SIZE), "the add link is park + load + swap + unpark + add");
   Assert::check((gr.size - gp.size) == ((((Emit::ABS_SIZE + Emit::ABS_SIZE) + Emit::ALU_SIZE) + Emit::ABS_SIZE) + Emit::DIV_REM_SIZE), "the remainder link is the same shape, one wider op");
   // C_TEXT carries no padding: the add link already spends every one of the
   // C_TEXT bytes its two source bytes declare, so raising the envelope
   // turns this red — the over-cover direction of Law 4, machine-held.
   Assert::check((gp.size - g5.size) >= (C_TEXT * (np - n5)), "C_TEXT is no larger than a link the emitter really spells");
   // And C_TEXT is NOT a per-link ratio: the remainder link outruns it. The
   // envelope holds over the WHOLE source — the carve prologue, the
   // declarations and the statement spelling emit nothing — never link by
   // link. (The old reading claimed the opposite; the machine refutes it.)
   Assert::check((gr.size - gp.size) > (C_TEXT * (nr - np)), "one link may outrun C_TEXT — the envelope is amortized");
   Assert::check((gr.size - Elf::TEXT_OFF2) <= (C_TEXT * nr), "and the program that spells it still obeys the envelope");
   Floor::munmap(base, ELF_PAIR + (IR_FIELD)::usize);
}

test fn the_input_path_keeps_the_shared_refusal_order() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let dup = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet n = 1;\nif n < 1 { 0 } else { 1 }\n}\n"::String<512>, r, ir);
   Assert::check(dup.err == 9, "a name bound twice is the duplicate law");
   let five = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nlet d = 1;\nif n < 1 { 0 } else { c % 3 }\n}\n"::String<512>, r, ir);
   Assert::check(five.err == 14, "the carve's two lets count against the four");
   let unknown = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nif n < 1 { 0 } else { z }\n}\n"::String<512>, r, ir);
   Assert::check(unknown.err == 1, "a name no declaration carries is a shape error");
   let arity = compile_str("mod Main\nconst K: Int = 8;\nfn s(x: Int) -> Int { x + 1 }\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif n < 1 { 0 } else { s(c, 1) }\n}\n"::String<512>, r, ir);
   Assert::check(arity.err == 11, "an emitted call matches its declared arity");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

// ── the plex in the frame — the record local's own cells ──────────────────

test fn a_mutable_record_local_occupies_its_rows_words_of_the_plex() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let bare = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\n7\n}\n"::String<512>, r, ir);
   Assert::check(bare.err == 0, "the carve alone compiles");
   Assert::check(u64_at(r, 160) == 8, "and its plex is the carve and nothing else");
   let held = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 4, b: 40 };\nw.a\n}\n"::String<512>, r, ir);
   Assert::check(held.err == 0, "a mutable record local compiles");
   Assert::check(u64_at(r, 160) == 24, "its two words stand in the plex though both leaves FOLD and one is never read");
   let stored = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 4, b: 40 };\nw.a with mut 2;\nw.a\n}\n"::String<512>, r, ir);
   Assert::check(stored.err == 0, "a store into one of them compiles");
   Assert::check(u64_at(r, 160) == 24, "and moves no word of the plex — the local was already memory");
   let nested = compile_str("mod Main\nrecord A { s: Int }\nrecord Q { h: A, g: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut z: Q = Q { h: A { s: 40 }, g: 2 };\nz.h.s with mut 4;\nz.h.s\n}\n"::String<512>, r, ir);
   Assert::check(nested.err == 0, "a nested path stores through the composed offset");
   Assert::check(u64_at(r, 160) == 24, "and the composed row is the same two words");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

test fn a_field_path_resolves_against_the_table_and_nowhere_else() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let nofield = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 4, b: 40 };\nw.c with mut 2;\nw.a\n}\n"::String<512>, r, ir);
   Assert::check(nofield.err == 1, "a field no row declares is no address to store at");
   let stops = compile_str("mod Main\nrecord A { s: Int }\nrecord Q { h: A, g: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut z: Q = Q { h: A { s: 40 }, g: 2 };\nz.h with mut 4;\nz.g\n}\n"::String<512>, r, ir);
   Assert::check(stops.err == 1, "a path that stops on a record names no word");
   let bare = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 4, b: 40 };\nw\n}\n"::String<512>, r, ir);
   Assert::check(bare.err == 1, "a record is not one number, on the emitted path too");
   let notrow = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: Int = 4;\nw\n}\n"::String<512>, r, ir);
   Assert::check(notrow.err == 1, "a mutable local's declared type is a RECORD row or nothing");
   let crossed = compile_str("mod Main\nrecord A { s: Int }\nrecord Q { h: A, g: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut z: Q = A { s: 4 };\nz.g\n}\n"::String<512>, r, ir);
   Assert::check(crossed.err == 1, "the literal's head is the declared row, or it is no shape");
   let short = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 4 };\nw.a\n}\n"::String<512>, r, ir);
   Assert::check(short.err == 1, "under-cover refuses at the binder — the fold's own law (Law 4)");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

test fn the_store_envelope_is_four_and_a_fifth_names_it() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let four = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 1, b: 2 };\nw.a with mut 1;\nw.a with mut 2;\nw.a with mut 3;\nw.a with mut 4;\nw.a\n}\n"::String<512>, r, ir);
   Assert::check(four.err == 0, "four stores are the shape");
   let five = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 1, b: 2 };\nw.a with mut 1;\nw.a with mut 2;\nw.a with mut 3;\nw.a with mut 4;\nw.a with mut 5;\nw.a\n}\n"::String<512>, r, ir);
   Assert::check(five.err == 18, "a fifth names the store envelope");
   Assert::check(Eval::MAX_STORES == 4, "the envelope has ONE declaration");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

// The list bound is the shared table's 20th row and it is refused BEFORE the
// carve is read, so the emitted path and the pure one name it alike — the
// driver renders it 83 by the one `63 + err` law (Main.ck) and by no second.
test fn a_list_bound_outside_the_envelope_refuses_on_the_emitted_path_too() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let over = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut xs: List<Int, 17> = [1];\n4\n}\n"::String<512>, r, ir);
   Assert::check(over.err == 20, "a bound past the envelope has no row to stand in, on this path too (Law 1)");
   Assert::check(Table::MAX_LIST_N == 16, "and the envelope has ONE declaration");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

test fn a_fifth_distinct_instantiation_refuses_on_the_emitted_path_too() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let five = compile_str("mod Main\nconst K: Int = 8;\nfn f() -> Int { let a: List<Int, 1> = [1]; let b: List<Int, 2> = [1]; let c: List<Int, 3> = [1]; let d: List<Int, 4> = [1]; 1 }\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut e: List<Int, 5> = [1];\n4\n}\n"::String<512>, r, ir);
   Assert::check(five.err == 19, "a fifth DISTINCT instantiation has no row to stand in, on this path too (Law 1)");
   Assert::check(Table::MAX_LISTS == 4, "and the row cap has ONE declaration");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

// A list a program only READS is a value the compiler computed, so it
// occupies no memory and states no instruction: the emitted path folds it
// through the very same walk the pure one does and lands on the fixed exit
// record, no segment gained and no slot reserved. That is the whole of Law 1
// on this shape — the elements, the bound's zeros and the indices are all
// numbers by the time an image exists.
test fn a_pure_list_program_is_still_the_fixed_exit_record() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let g = compile_str("mod Main\nfn main() -> Int { let xs: List<Int, 8> = [40, 2]; (xs[0] + xs[1]) + xs[5] }"::String<512>, r, ir);
   Assert::check(g.err == 0, "the binder, two written elements and one of the bound's zeros compile");
   Assert::check(g.size == 132, "to the fixed exit record — a folded list occupies no memory (Law 1)");
   Assert::check((u32_at(r, 56) % 65536) == 1, "and gains no segment");
   Assert::check(Bytes::at(r, 121) == 42::u8, "the exit immediate is the one number the body folds to");
   let past = compile_str("mod Main\nfn main() -> Int { let xs: List<Int, 4> = [42]; xs[4] }"::String<512>, r, ir);
   Assert::check(past.err == 15, "and an index past the bound names the envelope law on this path too");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

test fn a_store_widens_the_locals_interval_and_the_exit_law_reads_it() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let byte = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 4, b: 40 };\nw.a with mut (Bytes::at(q, 0))::Int % 100;\nw.a + w.b\n}\n"::String<512>, r, ir);
   Assert::check(byte.err == 0, "0..99 joined with the leaves proves 0..199 for the exit");
   let wide = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 4, b: 40 };\nw.a with mut (Bytes::at(q, 0))::Int;\nw.a + w.b\n}\n"::String<512>, r, ir);
   Assert::check(wide.err == 2, "0..255 joined with 40 does not fit the exit — refused, never masked");
   let read = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 4, b: 40 };\nw.a with mut Floor::read_bytes(0, q, K);\nw.a\n}\n"::String<512>, r, ir);
   Assert::check(read.err == 2, "the kernel's -4095..len joins in whole, and does not fit either");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

test fn the_record_local_counts_and_writes_byte_for_byte() -> Unit {
   let base = Floor::mmap(ELF_PAIR + (IR_FIELD)::usize);
   let a = Region { offset: base, size: ELF_SCRATCH };
   let b = Region { offset: base + ELF_SCRATCH, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_PAIR, size: (IR_FIELD)::usize };
   let g = compile_twice("mod Main\nrecord A { s: Int }\nrecord Q { h: A, g: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut z: Q = Q { h: A { s: 40 }, g: 2 };\nz.h.s with mut (Bytes::at(q, 0))::Int % 100;\nz.h.s + z.g\n}\n"::String<512>, a, b, ir);
   Assert::check(g.e1 == 0, "the nested store compiles");
   Assert::check(g.e1 == g.e2, "twice, to the same verdict");
   Assert::check(g.s1 == g.s2, "and the same declared size");
   Assert::check(g.same, "the two images are byte-equal");
   Assert::check(g.sealed, "and neither wrote past the size it declared");
   Floor::munmap(base, ELF_PAIR + (IR_FIELD)::usize);
}

// ── the list in the frame — the emitted local's own cells ─────────────────

// The plex reads the RESERVATION and nothing else: `res(R)/64` words, the
// bound's, never the literal's — and the list value's own two descriptor
// words occupy none of it, because a position and a length the compiler
// computes are numbers, not memory (Law 1, the folded-let precedent).
test fn a_mutable_list_local_reserves_its_bound_and_not_its_literal() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let short = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut xs: List<Int, 4> = [4, 40];\nxs[0]\n}\n"::String<512>, r, ir);
   Assert::check(short.err == 0, "a mutable list local compiles");
   Assert::check(u64_at(r, 160) == 40, "its FOUR element words stand in the plex though the literal writes two");
   Assert::check(u64_at(r, 160) == (8 + (8 * 4)), "40 is the carve plus res/64 — the sigma law, spelled");
   let full = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut xs: List<Int, 4> = [4, 40, 0, 0];\nxs[0]\n}\n"::String<512>, r, ir);
   Assert::check(full.err == 0, "a literal that fills the bound compiles");
   Assert::check(u64_at(r, 160) == 40, "and moves no word — the reservation follows the BOUND, never the length");
   let two = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut xs: List<Int, 2> = [4, 40];\nxs[0]\n}\n"::String<512>, r, ir);
   Assert::check(two.err == 0, "a narrower bound compiles");
   Assert::check(u64_at(r, 160) == 24, "and reserves two words: the bound is the number the plex reads");
   let plexes = compile_str("mod Main\nrecord P { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut ps: List<P, 2> = [ P { a: 4, b: 40 } ];\nps[0].a\n}\n"::String<512>, r, ir);
   Assert::check(plexes.err == 0, "a record-element list compiles");
   Assert::check(u64_at(r, 160) == 40, "and reserves stride x N — two elements of the row's own two words");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

// The store's own laws, all four read off the ONE address law `gtarget_at`
// states: a store lands where a load of the same path reads, it moves no word
// of the plex (the local was already the whole reservation), the local's ONE
// interval covers every element word, and the index is a number the compiler
// computes or it is no index at all.
test fn a_list_element_store_lands_in_the_reservation_the_binder_laid() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let held = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut xs: List<Int, 4> = [4, 40];\nxs[0] + xs[1]\n}\n"::String<512>, r, ir);
   Assert::check(held.err == 0, "the binder and two index loads compile");
   // words(main) = the bound's four element words + the ONE temp `xs[0] +
   // xs[1]` parks its left operand in: plex = 8 + 8*5 = 48.
   Assert::check(u64_at(r, 160) == 48, "over the bound's four words and the sum's one temp");
   let stored = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut xs: List<Int, 4> = [4, 40];\nxs[0] with mut (Bytes::at(q, 0))::Int % 100;\nxs[0] + xs[1]\n}\n"::String<512>, r, ir);
   Assert::check(stored.err == 0, "a store into one of them compiles");
   Assert::check(u64_at(r, 160) == 48, "and moves no word of the plex — the local was already memory");
   Assert::check(stored.size != held.size, "the store is emitted: the image is not the one without it");
   let past = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut xs: List<Int, 4> = [30];\nxs[2] with mut (Bytes::at(q, 0))::Int % 100;\nxs[0] + xs[2]\n}\n"::String<512>, r, ir);
   Assert::check(past.err == 0, "a store past the written length lands inside the bound");
   Assert::check(u64_at(r, 160) == 48, "in a word the binder had already laid zero");
   let wide = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut xs: List<Int, 4> = [4, 40];\nxs[0] with mut (Bytes::at(q, 0))::Int;\nxs[0] + xs[1]\n}\n"::String<512>, r, ir);
   Assert::check(wide.err == 2, "0..255 joins the local's ONE interval and 0..510 does not fit the exit");
   let bound = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut xs: List<Int, 4> = [4, 40];\nxs[4] with mut 3;\nxs[0]\n}\n"::String<512>, r, ir);
   Assert::check(bound.err == 15, "a store past the bound names the envelope law, the load's own row");
   let runtime = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut xs: List<Int, 4> = [4, 40];\nxs[(Bytes::at(q, 0))::Int]\n}\n"::String<512>, r, ir);
   Assert::check(runtime.err == 1, "an index the compiler cannot compute is no index (Law 1)");
   let notalist = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 4, b: 40 };\nw[0]\n}\n"::String<512>, r, ir);
   Assert::check(notalist.err == 1, "a record has no index, and the one address law says so");
   let bare = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut xs: List<Int, 4> = [4, 40];\nxs\n}\n"::String<512>, r, ir);
   Assert::check(bare.err == 1, "and a list is not one number, on the emitted path too");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

test fn the_list_local_counts_and_writes_byte_for_byte() -> Unit {
   let base = Floor::mmap(ELF_PAIR + (IR_FIELD)::usize);
   let a = Region { offset: base, size: ELF_SCRATCH };
   let b = Region { offset: base + ELF_SCRATCH, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_PAIR, size: (IR_FIELD)::usize };
   let leaf = compile_twice("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut xs: List<Int, 4> = [30];\nxs[2] with mut (Bytes::at(q, 0))::Int % 100;\nxs[0] + xs[2]\n}\n"::String<512>, a, b, ir);
   Assert::check(leaf.e1 == 0, "the reservation, the zeros and the store compile");
   Assert::check(leaf.e1 == leaf.e2, "twice, to the same verdict");
   Assert::check(leaf.s1 == leaf.s2, "and the same declared size");
   Assert::check(leaf.same, "the two images are byte-equal");
   Assert::check(leaf.sealed, "and neither wrote past the size it declared");
   let plex = compile_twice("mod Main\nrecord P { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut ps: List<P, 2> = [ P { a: 4, b: 40 } ];\nps[1].a with mut (Bytes::at(q, 0))::Int % 100;\nps[0].a + ps[1].a\n}\n"::String<512>, a, b, ir);
   Assert::check(plex.e1 == 0, "a record element's own field path stores through the composed offset");
   Assert::check(plex.e1 == plex.e2, "twice, to the same verdict");
   Assert::check(plex.s1 == plex.s2, "and the same declared size");
   Assert::check(plex.same, "the two images are byte-equal");
   Assert::check(plex.sealed, "and neither wrote past the size it declared");
   Floor::munmap(base, ELF_PAIR + (IR_FIELD)::usize);
}

// The annotated binder is ONE law on both paths: `Eval::binder_at` is the one
// walk, and a value meets its declared type at the declaration, both
// directions (Law 4). Admitting the annotation where a body folds and
// refusing it where a body emits would be the per-type carve-out Law 2
// forbids — this cell is that divergence, closed.
test fn an_annotated_binder_meets_its_declared_type_on_the_emitted_path_too() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let ok = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet x: Int = 41;\nif n < 1 { x } else { x + 1 }\n}\n"::String<512>, r, ir);
   Assert::check(ok.err == 0, "an annotated scalar let compiles where the fold accepts one");
   Assert::check(u64_at(r, 160) == 24, "and its value FOLDS, so only the read's own slot is memory");
   let over = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet x: u8 = 300;\nif n < 1 { 0 } else { x }\n}\n"::String<512>, r, ir);
   Assert::check(over.err == 3, "a folded value outside its declared width is refused at the binder");
   let runtime = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet x: u8 = n;\nif n < 1 { 0 } else { x }\n}\n"::String<512>, r, ir);
   Assert::check(runtime.err == 3, "and a runtime one whose INTERVAL leaves it is refused the same way — never masked");
   let fits = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet x: u8 = (Bytes::at(q, 0))::Int;\nif n < 1 { 0 } else { x }\n}\n"::String<512>, r, ir);
   Assert::check(fits.err == 0, "an interval INSIDE the declared width is the shape — exact, both directions");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

// ── the owner's program, proven by the machine ────────────────────────────
// The commissioned shape (list_plan.md §0.2): a record-element list bound at
// four, a literal that writes ONE element, a store at index 2, and the read
// back. It stands here twice because `compile` has two paths and the same
// program means the same thing on both: the pure path computes the number,
// the emitted path lays the reservation. Which path a program takes is the
// carve's own question, never the list's.
test fn the_owners_record_element_program_folds_where_it_carries_no_store() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let read = compile_str("mod Main\nrecord Person { Age: Int, Alive: Int }\nfn main() -> Int { let people: List<Person, 4> = [ Person { Age: 40, Alive: 1 }, Person { Age: 2, Alive: 1 } ]; people[0].Age + people[1].Age }"::String<512>, r, ir);
   Assert::check(read.err == 0, "the owner's record elements fold to one number");
   Assert::check(read.size == 132, "and the image is the fixed exit record — a folded program owns no plex");
   let mutable = compile_str("mod Main\nrecord Person { Age: Int, Alive: Int }\nfn main() -> Int { let mut people: List<Person, 4> = [ Person { Age: 42, Alive: 1 } ]; people[2].Age with mut 32; people[2].Age }"::String<512>, r, ir);
   Assert::check(mutable.err == 1, "and the store is no number this path computes — the mutation law, one axis over (Law 2)");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

// The same program where a carve makes it memory: the plex reserves the
// BOUND over the record row's stride — 4 x 128 bits = 8 words — the literal's
// one element notwithstanding, and index 2's field word is the one the store
// wrote and the load reads. Exit 32 is the owner's own number, here derived
// from the input byte because a program that folds its tail is not this path.
test fn the_owners_record_element_program_stands_in_the_bounds_reservation() -> Unit {
   let base = Floor::mmap(ELF_PAIR + (IR_FIELD)::usize);
   let a = Region { offset: base, size: ELF_SCRATCH };
   let b = Region { offset: base + ELF_SCRATCH, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_PAIR, size: (IR_FIELD)::usize };
   let owner = "mod Main\nrecord Person { Age: Int, Alive: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut people: List<Person, 4> = [ Person { Age: 42, Alive: 1 } ];\npeople[2].Age with mut (Bytes::at(q, 0))::Int % 100;\npeople[2].Age\n}\n"::String<512>;
   let g = compile_str(owner, a, ir);
   Assert::check(g.err == 0, "the owner's program compiles on the emitted path");
   // words(main) = the bound's EIGHT element words — 4 x 128 bits over the
   // record row's own stride — plus the ONE temp the store's value parks in;
   // plex = 8 + 8*9 = 80. The literal writes one element and moves none of it.
   Assert::check(u64_at(a, 160) == 80, "its plex is the carve, the bound's own reservation and the store's one temp");
   Assert::check(u64_at(a, 160) == (8 + (8 * (8 + 1))), "the eight are 4 x 128 bits, read off the record row's stride — the sigma law, spelled");
   let twice = compile_twice(owner, a, b, ir);
   Assert::check(twice.e1 == 0, "and twice");
   Assert::check(twice.e1 == twice.e2, "to the same verdict");
   Assert::check(twice.s1 == twice.s2, "the same declared size");
   Assert::check(twice.same, "and one image, byte for byte");
   Assert::check(twice.sealed, "neither writing past the size it declared");
   Floor::munmap(base, ELF_PAIR + (IR_FIELD)::usize);
}

// The standing verdict of this slice over the EMITTED call path: a list
// crosses no emitted boundary yet. A `let mut` list is runtime memory a
// store may have moved, so its argument must never silently fold through
// Eval's literal-reading walk — and the real crossing is by value as an
// ordered word sequence (docs/values.md): a list param as res(row)/64 words
// of the callee's frame plex, filled by the call site's copy exactly as a
// scalar argument is — derived, ordinary, and outside this slice's roster.
// Until it lands the site refuses (err 1); the PURE path is where a list
// crosses — the corpus row exit_list_param_42.ck rides it — and this cell
// keeps the two paths from drifting into two laws (Law 2).
test fn the_emitted_call_path_carries_no_list_argument() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let binding = compile_str("mod Main\nconst K: Int = 8;\nfn f(xs: List<Int, 4>) -> Int { xs[0] }\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut xs: List<Int, 4> = [4, 40];\nf(xs)\n}\n"::String<512>, r, ir);
   Assert::check(binding.err == 1, "a mutable list binding is no argument the emitted path carries");
   let number = compile_str("mod Main\nconst K: Int = 8;\nfn f(xs: List<Int, 4>) -> Int { xs[0] }\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nf(3)\n}\n"::String<512>, r, ir);
   Assert::check(number.err == 1, "and a call to a list-parameter fn refuses at the site — the boundary law, not a fold that never read the list");
   let scalar = compile_str("mod Main\nconst K: Int = 8;\nfn g(k: Int) -> Int { k }\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\ng(3)\n}\n"::String<512>, r, ir);
   Assert::check(scalar.err == 0, "a NUMBER argument still crosses exactly as it did");
   let declared = compile_str("mod Main\nconst K: Int = 8;\nfn f(xs: List<Int, 4>) -> Int { xs[0] }\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\n7\n}\n"::String<512>, r, ir);
   Assert::check(declared.err == 0, "and a list-parameter fn merely DECLARED compiles: the refusal is the crossing's, not the signature's");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}
