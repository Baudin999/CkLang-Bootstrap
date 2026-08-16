mod Ir

// Ir — impl: the row law, the size law, and the one walk that turns rows
// into bytes.
//
// Nothing here decides anything. `put` computes a row's address from its
// index by the one stride the compiler folded, `size_of` reads the encoder's
// own declared length, and `flush` names an encoder per op and threads `at`
// through it exactly as Emit's own composed sequences do. The seam is
// deliberately thin: every fact about an instruction is stated ONCE, in
// Emit, and this module carries only the correspondence.

// ── the reading direction of Emit::put_i64 ────────────────────────────────
// `put_i64` lays byte k as `(v >> 8k) & 255`. Read back, that is Horner from
// the top byte down over the byte's own place value, with the top byte taken
// SIGNED — a rel32 is negative for a body already laid, and a stream that
// read it unsigned would hand the encoder a different number than the
// generator meant (Law 4).

const BYTE_RADIX: Int = 256;         // the place value of one byte
const SIGN_BIT: Int = 128;           // the top byte's sign, two's complement

fn byte_of(ir: Region, at: Int) -> Int = Bytes::at(ir, at)::Int

fn word_at(ir: Region, at: Int) -> Int {
   let b7 = byte_of(ir, at + 7);
   let top = if b7 >= SIGN_BIT { b7 - BYTE_RADIX } else { b7 };
   let h6 = (top * BYTE_RADIX) + byte_of(ir, at + 6);
   let h5 = (h6 * BYTE_RADIX) + byte_of(ir, at + 5);
   let h4 = (h5 * BYTE_RADIX) + byte_of(ir, at + 4);
   let h3 = (h4 * BYTE_RADIX) + byte_of(ir, at + 3);
   let h2 = (h3 * BYTE_RADIX) + byte_of(ir, at + 2);
   let h1 = (h2 * BYTE_RADIX) + byte_of(ir, at + 1);
   (h1 * BYTE_RADIX) + byte_of(ir, at)
}

// ── the stream ────────────────────────────────────────────────────────────

fn row_off(i: Int) -> Int = ROWS_OFF + (i * INSTR_SIZE)

fn put(ir: Region, i: Int, ins: Instr) -> Int {
   let base = row_off(i);
   Emit::put_i64(ir, base + OP_OFF, ins.op);
   Emit::put_i64(ir, base + A_OFF, ins.a);
   Emit::put_i64(ir, base + B_OFF, ins.b);
   Emit::put_i64(ir, base + C_OFF, ins.c);
   i + 1
}

fn row_at(ir: Region, i: Int) -> Instr {
   let base = row_off(i);
   Instr {
      op: word_at(ir, base + OP_OFF),
      a: word_at(ir, base + A_OFF),
      b: word_at(ir, base + B_OFF),
      c: word_at(ir, base + C_OFF),
   }
}

// ── the header words — the stream's own fill level ────────────────────────
// `put` and `row_at` above are the raw row law and stay exactly that: an
// index in, an address out. Everything below is the stream ON TOP of that
// law — the three words that say how much of it stands — and `push` is the
// only writer of them, so the totals and the rows have one author and cannot
// disagree (Law 4).

fn reset(ir: Region) -> Int {
   Emit::put_i64(ir, N_OFF, 0);
   Emit::put_i64(ir, TEXT_OFF, 0);
   Emit::put_i64(ir, STEPS_OFF, 0);
   0
}

fn push(ir: Region, ins: Instr) -> Int {
   let next = put(ir, word_at(ir, N_OFF), ins);
   Emit::put_i64(ir, N_OFF, next);
   Emit::put_i64(ir, TEXT_OFF, word_at(ir, TEXT_OFF) + size_of(ins.op));
   Emit::put_i64(ir, STEPS_OFF, word_at(ir, STEPS_OFF) + steps_of(ins.op));
   next
}

fn totals(ir: Region) -> IrRes = IrRes {
   n: word_at(ir, N_OFF),
   text: word_at(ir, TEXT_OFF),
   steps: word_at(ir, STEPS_OFF),
}

// ── the size law — each arm is the encoder's own const ────────────────────

fn size_of(op: Int) -> Int {
   if op == OP_LOAD_RAX { Emit::ABS_SIZE }
   else if op == OP_LOAD_RCX { Emit::ABS_SIZE }
   else if op == OP_LOADB_RAX { Emit::LOADB_SIZE }
   else if op == OP_STORE_RAX { Emit::ABS_SIZE }
   else if op == OP_IMM_RAX { Emit::IMM_SIZE }
   else if op == OP_IMM_RCX { Emit::IMM_SIZE }
   else if op == OP_IMM_RDI { Emit::IMM_SIZE }
   else if op == OP_IMM_RSI { Emit::IMM_SIZE }
   else if op == OP_IMM_RDX { Emit::IMM_SIZE }
   else if op == OP_RCX_FROM_RAX { Emit::ALU_SIZE }
   else if op == OP_ADD_RCX { Emit::ALU_SIZE }
   else if op == OP_SUB_RCX { Emit::ALU_SIZE }
   else if op == OP_MUL_RCX { Emit::MUL_SIZE }
   else if op == OP_DIV_QUOT { Emit::DIV_QUOT_SIZE }
   else if op == OP_DIV_REM { Emit::DIV_REM_SIZE }
   else if op == OP_NOT01 { Emit::NOT01_SIZE }
   else if op == OP_CMP_SET { Emit::CMP_SET_SIZE }
   else if op == OP_TEST_RAX { Emit::ALU_SIZE }
   else if op == OP_JZ { Emit::JCC_SIZE }
   else if op == OP_JNZ { Emit::JCC_SIZE }
   else if op == OP_JMP { Emit::JMP_SIZE }
   else if op == OP_CALL { Emit::CALL_SIZE }
   else if op == OP_RET { Emit::RET_SIZE }
   else if op == OP_SYSCALL2 { Emit::SYSCALL_SIZE }
   else if op == OP_READ { Emit::READ_SIZE }
   else if op == OP_EXIT_RAX { Emit::EXIT_RAX_SIZE }
   else { 0 }
}

// ── the STEP law — each arm is the encoder's own const (Law 6) ────────────
// The same twenty-six-arm correspondence `size_of` is, over the other number
// an instruction carries. A composed encoder — `read`, `exit_rax`, the two
// division sequences, `cmp_set` — states ONE `*_STEPS` const for its whole
// sequence, already summed at its own declaration, so this module reads that
// const and never re-adds its parts: the count a caller gets and the count
// the encoder states are one declaration (Law 2).

fn steps_of(op: Int) -> Int {
   if op == OP_LOAD_RAX { Emit::ABS_STEPS }
   else if op == OP_LOAD_RCX { Emit::ABS_STEPS }
   else if op == OP_LOADB_RAX { Emit::LOADB_STEPS }
   else if op == OP_STORE_RAX { Emit::ABS_STEPS }
   else if op == OP_IMM_RAX { Emit::IMM_STEPS }
   else if op == OP_IMM_RCX { Emit::IMM_STEPS }
   else if op == OP_IMM_RDI { Emit::IMM_STEPS }
   else if op == OP_IMM_RSI { Emit::IMM_STEPS }
   else if op == OP_IMM_RDX { Emit::IMM_STEPS }
   else if op == OP_RCX_FROM_RAX { Emit::ALU_STEPS }
   else if op == OP_ADD_RCX { Emit::ALU_STEPS }
   else if op == OP_SUB_RCX { Emit::ALU_STEPS }
   else if op == OP_MUL_RCX { Emit::MUL_STEPS }
   else if op == OP_DIV_QUOT { Emit::DIV_QUOT_STEPS }
   else if op == OP_DIV_REM { Emit::DIV_REM_STEPS }
   else if op == OP_NOT01 { Emit::NOT01_STEPS }
   else if op == OP_CMP_SET { Emit::CMP_SET_STEPS }
   else if op == OP_TEST_RAX { Emit::ALU_STEPS }
   else if op == OP_JZ { Emit::JCC_STEPS }
   else if op == OP_JNZ { Emit::JCC_STEPS }
   else if op == OP_JMP { Emit::JMP_STEPS }
   else if op == OP_CALL { Emit::CALL_STEPS }
   else if op == OP_RET { Emit::RET_STEPS }
   else if op == OP_SYSCALL2 { Emit::SYSCALL_STEPS }
   else if op == OP_READ { Emit::READ_STEPS }
   else if op == OP_EXIT_RAX { Emit::EXIT_RAX_STEPS }
   else { 0 }
}

// ── the byte walk ─────────────────────────────────────────────────────────
// One row, one encoder. An op off the roster lays nothing and returns `at`
// unmoved — the same nothing `size_of` measures as 0, so the two statements
// agree on the absence as exactly as they agree on every instruction.

fn emit_one(out: Region, at: Int, ins: Instr) -> Int {
   if ins.op == OP_LOAD_RAX { Emit::load_rax(out, at, ins.a) }
   else if ins.op == OP_LOAD_RCX { Emit::load_rcx(out, at, ins.a) }
   else if ins.op == OP_LOADB_RAX { Emit::loadb_rax(out, at, ins.a) }
   else if ins.op == OP_STORE_RAX { Emit::store_rax(out, at, ins.a) }
   else if ins.op == OP_IMM_RAX { Emit::imm_rax(out, at, ins.a) }
   else if ins.op == OP_IMM_RCX { Emit::imm_rcx(out, at, ins.a) }
   else if ins.op == OP_IMM_RDI { Emit::imm_rdi(out, at, ins.a) }
   else if ins.op == OP_IMM_RSI { Emit::imm_rsi(out, at, ins.a) }
   else if ins.op == OP_IMM_RDX { Emit::imm_rdx(out, at, ins.a) }
   else if ins.op == OP_RCX_FROM_RAX { Emit::rcx_from_rax(out, at) }
   else if ins.op == OP_ADD_RCX { Emit::add_rcx(out, at) }
   else if ins.op == OP_SUB_RCX { Emit::sub_rcx(out, at) }
   else if ins.op == OP_MUL_RCX { Emit::mul_rcx(out, at) }
   else if ins.op == OP_DIV_QUOT { Emit::div_quot(out, at) }
   else if ins.op == OP_DIV_REM { Emit::div_rem(out, at) }
   else if ins.op == OP_NOT01 { Emit::not01(out, at) }
   else if ins.op == OP_CMP_SET { Emit::cmp_set(out, at, ins.a) }
   else if ins.op == OP_TEST_RAX { Emit::test_rax(out, at) }
   else if ins.op == OP_JZ { Emit::jz(out, at, ins.a) }
   else if ins.op == OP_JNZ { Emit::jnz(out, at, ins.a) }
   else if ins.op == OP_JMP { Emit::jmp(out, at, ins.a) }
   else if ins.op == OP_CALL { Emit::call(out, at, ins.a) }
   else if ins.op == OP_RET { Emit::ret(out, at) }
   else if ins.op == OP_SYSCALL2 { Emit::syscall2(out, at) }
   else if ins.op == OP_READ { Emit::emit_read(out, at, ins.a, ins.b, ins.c) }
   else if ins.op == OP_EXIT_RAX { Emit::emit_exit_rax(out, at) }
   else { at }
}

// The walk is a LOOP, not a recursion: a row per source byte is a depth the
// frame law would have to reserve stack for, and there is no such stack — a
// fn's frame is a field (Gen.ckh). `while<N>` takes an integer LITERAL bound
// and no const expression (E0124, probed 2026-08-16), so the envelope is
// spelled here as its own number and `the_envelope_is_the_composed_sum` pins
// that number equal to `MAX_INSTRS`: the two spellings cannot drift, because
// the cell fails the day one of them moves.

fn flush(ir: Region, out: Region, at: Int) -> Int {
   let n = word_at(ir, N_OFF);
   let mut pos: Int = at;
   let mut i: Int = 0;
   while<196617> i < n {
      pos with mut emit_one(out, pos, row_at(ir, i));
      i with mut i + 1;
   }
   pos
}

// ── cells — the machine's word (Law 3) ────────────────────────────────────
// Each cell carves its regions from ONE reservation and releases it, the
// same one-reservation discipline as the program plex.

const SCRATCH: usize = 4096;         // three regions of a cell's working set
const TRIPLE: usize = 12288;

// The hand-built stream every byte-identity cell below uses: an immediate, a
// store over an absolute address, a jump BACKWARDS (the negative operand the
// signed reading exists for), the return, and the exit sequence — one row
// whose encoder is COMPOSED, so both totals are exercised over a row that is
// more than one machine instruction.
const CELL_ADDR: Int = 4198400;
const CELL_REL: Int = 0 - 9;
const CELL_ROWS: Int = 5;

fn build_cell_stream(ir: Region) -> IrRes {
   reset(ir);
   push(ir, Instr { op: OP_IMM_RAX, a: 7, b: 0, c: 0 });
   push(ir, Instr { op: OP_STORE_RAX, a: CELL_ADDR, b: 0, c: 0 });
   push(ir, Instr { op: OP_JMP, a: CELL_REL, b: 0, c: 0 });
   push(ir, Instr { op: OP_RET, a: 0, b: 0, c: 0 });
   push(ir, Instr { op: OP_EXIT_RAX, a: 0, b: 0, c: 0 });
   totals(ir)
}

fn lay_cell_stream_directly(out: Region) -> Int {
   let a1 = Emit::imm_rax(out, 0, 7);
   let a2 = Emit::store_rax(out, a1, CELL_ADDR);
   let a3 = Emit::jmp(out, a2, CELL_REL);
   let a4 = Emit::ret(out, a3);
   Emit::emit_exit_rax(out, a4)
}

test fn a_row_reads_back_and_its_neighbours_do_not_move() -> Unit {
   let base = Floor::mmap(SCRATCH);
   let ir = Region { offset: base, size: SCRATCH };
   put(ir, 0, Instr { op: OP_LOAD_RAX, a: 11, b: 12, c: 13 });
   put(ir, 1, Instr { op: OP_READ, a: 0, b: CELL_ADDR, c: 64 });
   put(ir, 2, Instr { op: OP_CMP_SET, a: 6, b: 0, c: 0 });
   Bytes::put(ir, row_off(3), 171::u8);        // 0xab, past what three rows claim

   let one = row_at(ir, 1);
   Assert::check(one.op == OP_READ, "row 1's op reads back");
   Assert::check(one.a == 0, "row 1's fd reads back");
   Assert::check(one.b == CELL_ADDR, "row 1's buffer address reads back");
   Assert::check(one.c == 64, "row 1's length reads back — c is read's alone");

   // The rewrite, with a NEGATIVE operand: the signed reading, both ways.
   let next = put(ir, 1, Instr { op: OP_CALL, a: CELL_REL, b: 0, c: 0 });
   Assert::check(next == 2, "put returns the next row's index");
   let again = row_at(ir, 1);
   Assert::check(again.op == OP_CALL, "the rewrite replaced the op");
   Assert::check(again.a == CELL_REL, "a negative rel32 survives the word law");
   Assert::check(again.b == 0, "the unused operand is zero, not the old buffer");
   Assert::check(again.c == 0, "the unused operand is zero, not the old length");

   let zero = row_at(ir, 0);
   Assert::check(zero.op == OP_LOAD_RAX, "row 0's op did not move");
   Assert::check((zero.a + zero.b) + zero.c == 36, "row 0's operands did not move");
   let two = row_at(ir, 2);
   Assert::check(two.op == OP_CMP_SET, "row 2's op did not move");
   Assert::check(two.a == 6, "row 2's comparison code did not move");
   Assert::check(Bytes::at(ir, row_off(3)) == 171::u8, "nothing was written past row 2");
   Floor::munmap(base, SCRATCH);
}

test fn flush_lays_exactly_what_the_encoders_lay() -> Unit {
   let base = Floor::mmap(TRIPLE);
   let ir = Region { offset: base, size: SCRATCH };
   let walked = Region { offset: base + SCRATCH, size: SCRATCH };
   let direct = Region { offset: base + (SCRATCH + SCRATCH), size: SCRATCH };

   let built = build_cell_stream(ir);
   Assert::check(built.n == CELL_ROWS, "five rows stood in the stream");
   Bytes::put(walked, built.text, 171::u8);    // past what the totals declare
   let after = flush(ir, walked, 0);
   let laid = lay_cell_stream_directly(direct);

   Assert::check(after == laid, "the walk ends where the encoders end");
   Assert::check(after == built.text, "and where the totals said it would");
   Assert::check(Bytes::byte_eq(walked, direct, after), "byte for byte, the same image");
   Assert::check(Bytes::at(walked, built.text) == 171::u8, "the walk wrote no byte past its declared length");
   Floor::munmap(base, TRIPLE);
}

// A non-zero start for the walk: `at + text` is the claim, and a walk begun
// at 0 could not tell that claim apart from `text` alone.
const CELL_AT: Int = 96;

test fn push_moves_all_three_header_words_and_nothing_else() -> Unit {
   let base = Floor::mmap(SCRATCH);
   let ir = Region { offset: base, size: SCRATCH };
   Assert::check(reset(ir) == 0, "the stream is born empty");
   Bytes::put(ir, row_off(2), 171::u8);        // 0xab, past the two rows pushed

   Assert::check(push(ir, Instr { op: OP_CMP_SET, a: 6, b: 0, c: 0 }) == 1,
      "the first push returns the fill level it established");
   let one = totals(ir);
   Assert::check(one.n == 1, "one row stands in the stream");
   Assert::check(one.text == size_of(OP_CMP_SET), "text moved by the row's own declared size");
   Assert::check(one.steps == steps_of(OP_CMP_SET), "steps moved by the row's own declared cost");

   Assert::check(push(ir, Instr { op: OP_READ, a: 0, b: CELL_ADDR, c: 64 }) == 2,
      "the second push returns the fill level it established");
   let two = totals(ir);
   Assert::check(two.n == 2, "two rows stand in the stream");
   Assert::check(two.text == (one.text + size_of(OP_READ)), "text moved by exactly the second row");
   Assert::check(two.steps == (one.steps + steps_of(OP_READ)), "steps moved by exactly the second row");

   // The rows landed where the header law says they land, and nowhere else.
   Assert::check(word_at(ir, ROWS_OFF + OP_OFF) == OP_CMP_SET, "row 0 stands at ROWS_OFF");
   Assert::check(word_at(ir, (ROWS_OFF + INSTR_SIZE) + C_OFF) == 64,
      "row 1 stands one stride past it");
   Assert::check(row_at(ir, 0).a == 6, "row 0 reads back as it was pushed");
   Assert::check(row_at(ir, 1).b == CELL_ADDR, "row 1 reads back as it was pushed");
   Assert::check(Bytes::at(ir, row_off(2)) == 171::u8, "push wrote no byte past the row it pushed");
   Floor::munmap(base, SCRATCH);
}

// The reserved row: a jump stands in the stream before the arm it clears has
// run, and the displacement lands in it once the arm's own rows have stated
// their Σ. The claim the generator rests on is that COMPLETING a row is not
// PRODUCING one — the op is the op it was reserved with, so the header words
// do not move and the row beside it does not either.
test fn a_reserved_row_completes_without_moving_a_header_word() -> Unit {
   let base = Floor::mmap(SCRATCH);
   let ir = Region { offset: base, size: SCRATCH };
   reset(ir);
   push(ir, Instr { op: OP_JZ, a: 0, b: 0, c: 0 });     // reserved: the arm has not run
   push(ir, Instr { op: OP_IMM_RAX, a: 7, b: 0, c: 0 }); // the arm, one row
   let before = totals(ir);
   Assert::check(before.n == 2, "two rows stand in the stream");

   // The arm's Σ — the one number the completion is allowed to be.
   let span = size_of(OP_IMM_RAX);
   Assert::check(put(ir, 0, Instr { op: OP_JZ, a: span, b: 0, c: 0 }) == 1,
      "completing row 0 hands back row 1, the same next index put always states");
   let after = totals(ir);
   Assert::check(after.n == before.n, "the fill level did not move");
   Assert::check(after.text == before.text, "nor the bytes the stream declares");
   Assert::check(after.steps == before.steps, "nor its Law-6 cost");
   Assert::check(row_at(ir, 0).a == span, "the displacement stands in the reserved row");
   Assert::check(row_at(ir, 0).op == OP_JZ, "which is still the op it was reserved with");
   Assert::check(row_at(ir, 1).a == 7, "and the arm's own row did not move");
   Floor::munmap(base, SCRATCH);
}

test fn the_totals_declare_what_the_walk_lays() -> Unit {
   let base = Floor::mmap(TRIPLE);
   let ir = Region { offset: base, size: SCRATCH };
   let walked = Region { offset: base + SCRATCH, size: SCRATCH };

   let built = build_cell_stream(ir);
   let after = flush(ir, walked, CELL_AT);
   Assert::check(built.text == (after - CELL_AT),
      "declared == actual: the header's text is the length the walk laid");
   let read_back = totals(ir);
   Assert::check(read_back.text == built.text, "the header still states it after the walk");
   Assert::check(read_back.n == CELL_ROWS, "the walk is a reader — it moved no header word");
   Assert::check(read_back.steps == built.steps, "nor the STEP word");
   Floor::munmap(base, TRIPLE);
}

test fn the_totals_state_the_streams_law_6_cost() -> Unit {
   let base = Floor::mmap(SCRATCH);
   let ir = Region { offset: base, size: SCRATCH };
   let built = build_cell_stream(ir);
   let sum = ((steps_of(OP_IMM_RAX) + steps_of(OP_STORE_RAX))
      + (steps_of(OP_JMP) + steps_of(OP_RET))) + steps_of(OP_EXIT_RAX);
   Assert::check(built.steps == sum, "the header's steps are Σ steps_of over exactly the rows");

   // The composed row carries its encoder's own summed const, so the Σ is
   // over INSTRUCTIONS and not over rows — the two differ here, which is why
   // the exit sequence is in the stream at all.
   Assert::check(steps_of(OP_EXIT_RAX) == ((Emit::ALU_STEPS + Emit::IMM_STEPS) + Emit::SYSCALL_STEPS),
      "the exit sequence costs its three instructions");
   Assert::check(built.steps == (CELL_ROWS + 2), "five rows, seven STEPs");
   Floor::munmap(base, SCRATCH);
}

test fn reset_is_the_streams_one_birth() -> Unit {
   let base = Floor::mmap(TRIPLE);
   let ir = Region { offset: base, size: SCRATCH };
   let walked = Region { offset: base + SCRATCH, size: SCRATCH };

   let built = build_cell_stream(ir);
   Assert::check(built.n == CELL_ROWS, "the stream stood full");
   Assert::check(reset(ir) == 0, "reset returns the fill level it establishes");
   let born = totals(ir);
   Assert::check(born.n == 0, "no row stands in the stream");
   Assert::check(born.text == 0, "no byte is declared");
   Assert::check(born.steps == 0, "no STEP is declared");

   Bytes::put(walked, CELL_AT, 171::u8);
   Assert::check(flush(ir, walked, CELL_AT) == CELL_AT, "a flush of it lays nothing");
   Assert::check(Bytes::at(walked, CELL_AT) == 171::u8, "not one byte");
   Floor::munmap(base, TRIPLE);
}

test fn size_of_is_the_encoders_own_declared_length() -> Unit {
   Assert::check(size_of(OP_LOAD_RAX) == Emit::ABS_SIZE, "load_rax is ABS_SIZE");
   Assert::check(size_of(OP_LOAD_RCX) == Emit::ABS_SIZE, "load_rcx is ABS_SIZE");
   Assert::check(size_of(OP_LOADB_RAX) == Emit::LOADB_SIZE, "loadb_rax is LOADB_SIZE");
   Assert::check(size_of(OP_STORE_RAX) == Emit::ABS_SIZE, "store_rax is ABS_SIZE");
   Assert::check(size_of(OP_IMM_RAX) == Emit::IMM_SIZE, "imm_rax is IMM_SIZE");
   Assert::check(size_of(OP_IMM_RCX) == Emit::IMM_SIZE, "imm_rcx is IMM_SIZE");
   Assert::check(size_of(OP_IMM_RDI) == Emit::IMM_SIZE, "imm_rdi is IMM_SIZE");
   Assert::check(size_of(OP_IMM_RSI) == Emit::IMM_SIZE, "imm_rsi is IMM_SIZE");
   Assert::check(size_of(OP_IMM_RDX) == Emit::IMM_SIZE, "imm_rdx is IMM_SIZE");
   Assert::check(size_of(OP_RCX_FROM_RAX) == Emit::ALU_SIZE, "rcx_from_rax is ALU_SIZE");
   Assert::check(size_of(OP_ADD_RCX) == Emit::ALU_SIZE, "add_rcx is ALU_SIZE");
   Assert::check(size_of(OP_SUB_RCX) == Emit::ALU_SIZE, "sub_rcx is ALU_SIZE");
   Assert::check(size_of(OP_MUL_RCX) == Emit::MUL_SIZE, "mul_rcx is MUL_SIZE");
   Assert::check(size_of(OP_DIV_QUOT) == Emit::DIV_QUOT_SIZE, "div_quot is DIV_QUOT_SIZE");
   Assert::check(size_of(OP_DIV_REM) == Emit::DIV_REM_SIZE, "div_rem is DIV_REM_SIZE");
   Assert::check(size_of(OP_NOT01) == Emit::NOT01_SIZE, "not01 is NOT01_SIZE");
   Assert::check(size_of(OP_CMP_SET) == Emit::CMP_SET_SIZE, "cmp_set is CMP_SET_SIZE");
   Assert::check(size_of(OP_TEST_RAX) == Emit::ALU_SIZE, "test_rax is ALU_SIZE");
   Assert::check(size_of(OP_JZ) == Emit::JCC_SIZE, "jz is JCC_SIZE");
   Assert::check(size_of(OP_JNZ) == Emit::JCC_SIZE, "jnz is JCC_SIZE");
   Assert::check(size_of(OP_JMP) == Emit::JMP_SIZE, "jmp is JMP_SIZE");
   Assert::check(size_of(OP_CALL) == Emit::CALL_SIZE, "call is CALL_SIZE");
   Assert::check(size_of(OP_RET) == Emit::RET_SIZE, "ret is RET_SIZE");
   Assert::check(size_of(OP_SYSCALL2) == Emit::SYSCALL_SIZE, "syscall2 is SYSCALL_SIZE");
   Assert::check(size_of(OP_READ) == Emit::READ_SIZE, "read is READ_SIZE");
   Assert::check(size_of(OP_EXIT_RAX) == Emit::EXIT_RAX_SIZE, "exit_rax is EXIT_RAX_SIZE");
   // The absence and the first code past the roster measure nothing — an op
   // this module does not name emits no byte (Law 4, the over-cover side).
   Assert::check(size_of(0) == 0, "code 0 is the absence and lays nothing");
   Assert::check(size_of(OP_EXIT_RAX + 1) == 0, "the roster ends at exit_rax");

   // Σ over the hand-built stream, from both sides: the sum of the parts, and
   // the length the walk actually laid.
   let base = Floor::mmap(TRIPLE);
   let ir = Region { offset: base, size: SCRATCH };
   let walked = Region { offset: base + SCRATCH, size: SCRATCH };
   let built = build_cell_stream(ir);
   let sum = ((size_of(OP_IMM_RAX) + size_of(OP_STORE_RAX)) + (size_of(OP_JMP) + size_of(OP_RET)))
      + size_of(OP_EXIT_RAX);
   Assert::check(built.text == sum, "the totals are Σ size_of over the rows");
   Assert::check(flush(ir, walked, 0) == sum, "and Σ is what the walk laid");
   Floor::munmap(base, TRIPLE);
}

test fn steps_of_is_the_encoders_own_declared_cost() -> Unit {
   Assert::check(steps_of(OP_LOAD_RAX) == Emit::ABS_STEPS, "load_rax is ABS_STEPS");
   Assert::check(steps_of(OP_LOAD_RCX) == Emit::ABS_STEPS, "load_rcx is ABS_STEPS");
   Assert::check(steps_of(OP_LOADB_RAX) == Emit::LOADB_STEPS, "loadb_rax is LOADB_STEPS");
   Assert::check(steps_of(OP_STORE_RAX) == Emit::ABS_STEPS, "store_rax is ABS_STEPS");
   Assert::check(steps_of(OP_IMM_RAX) == Emit::IMM_STEPS, "imm_rax is IMM_STEPS");
   Assert::check(steps_of(OP_IMM_RCX) == Emit::IMM_STEPS, "imm_rcx is IMM_STEPS");
   Assert::check(steps_of(OP_IMM_RDI) == Emit::IMM_STEPS, "imm_rdi is IMM_STEPS");
   Assert::check(steps_of(OP_IMM_RSI) == Emit::IMM_STEPS, "imm_rsi is IMM_STEPS");
   Assert::check(steps_of(OP_IMM_RDX) == Emit::IMM_STEPS, "imm_rdx is IMM_STEPS");
   Assert::check(steps_of(OP_RCX_FROM_RAX) == Emit::ALU_STEPS, "rcx_from_rax is ALU_STEPS");
   Assert::check(steps_of(OP_ADD_RCX) == Emit::ALU_STEPS, "add_rcx is ALU_STEPS");
   Assert::check(steps_of(OP_SUB_RCX) == Emit::ALU_STEPS, "sub_rcx is ALU_STEPS");
   Assert::check(steps_of(OP_MUL_RCX) == Emit::MUL_STEPS, "mul_rcx is MUL_STEPS");
   Assert::check(steps_of(OP_DIV_QUOT) == Emit::DIV_QUOT_STEPS, "div_quot is DIV_QUOT_STEPS");
   Assert::check(steps_of(OP_DIV_REM) == Emit::DIV_REM_STEPS, "div_rem is DIV_REM_STEPS");
   Assert::check(steps_of(OP_NOT01) == Emit::NOT01_STEPS, "not01 is NOT01_STEPS");
   Assert::check(steps_of(OP_CMP_SET) == Emit::CMP_SET_STEPS, "cmp_set is CMP_SET_STEPS");
   Assert::check(steps_of(OP_TEST_RAX) == Emit::ALU_STEPS, "test_rax is ALU_STEPS");
   Assert::check(steps_of(OP_JZ) == Emit::JCC_STEPS, "jz is JCC_STEPS");
   Assert::check(steps_of(OP_JNZ) == Emit::JCC_STEPS, "jnz is JCC_STEPS");
   Assert::check(steps_of(OP_JMP) == Emit::JMP_STEPS, "jmp is JMP_STEPS");
   Assert::check(steps_of(OP_CALL) == Emit::CALL_STEPS, "call is CALL_STEPS");
   Assert::check(steps_of(OP_RET) == Emit::RET_STEPS, "ret is RET_STEPS");
   Assert::check(steps_of(OP_SYSCALL2) == Emit::SYSCALL_STEPS, "syscall2 is SYSCALL_STEPS");
   Assert::check(steps_of(OP_READ) == Emit::READ_STEPS, "read is READ_STEPS");
   Assert::check(steps_of(OP_EXIT_RAX) == Emit::EXIT_RAX_STEPS, "exit_rax is EXIT_RAX_STEPS");
   Assert::check(steps_of(0) == 0, "code 0 is the absence and costs nothing");
   Assert::check(steps_of(OP_EXIT_RAX + 1) == 0, "the roster ends at exit_rax");
}

test fn the_envelope_is_the_composed_sum() -> Unit {
   Assert::check(A_OFF == Emit::I64_SIZE, "the row's fields are value words apart");
   Assert::check(INSTR_SIZE == 4 * Emit::I64_SIZE, "the stride is the record's four fields");
   Assert::check(C_OFF + Emit::I64_SIZE == INSTR_SIZE, "and nothing stands past the last field");
   Assert::check(MAX_INSTRS == (C_INSTR * Lexer::MAX_SOURCE) + (1 + Table::MAX_FNS),
      "the envelope is the amortized rows plus the exit and one ret per fn");
   Assert::check(MAX_INSTRS == 196617, "the literal the `while<N>` grammar demands is that same number");
   Assert::check(TEXT_OFF == Emit::I64_SIZE, "the header words are value words apart");
   Assert::check(ROWS_OFF == 3 * Emit::I64_SIZE, "three header words stand before row 0");
   Assert::check(STEPS_OFF + Emit::I64_SIZE == ROWS_OFF, "and nothing stands between the last of them and the rows");
   Assert::check(row_off(0) == ROWS_OFF, "row 0 begins where the header ends");
   Assert::check(IR_MAX == ROWS_OFF + (MAX_INSTRS * INSTR_SIZE),
      "the field is the header plus the envelope at the row stride");

   // The last row the envelope admits lands, and the caller owns the bound:
   // there is no fit check here and the region is carved to IR_MAX exactly.
   let base = Floor::mmap((IR_MAX)::usize);
   let ir = Region { offset: base, size: (IR_MAX)::usize };
   let last = MAX_INSTRS - 1;
   let next = put(ir, last, Instr { op: OP_EXIT_RAX, a: 0, b: 0, c: 0 });
   Assert::check(next == MAX_INSTRS, "the last row's successor is the envelope itself");
   Assert::check(row_at(ir, last).op == OP_EXIT_RAX, "the envelope's last row reads back");
   Assert::check(row_off(last) + INSTR_SIZE == IR_MAX, "and its last byte is the field's last byte");
   Floor::munmap(base, (IR_MAX)::usize);
}
