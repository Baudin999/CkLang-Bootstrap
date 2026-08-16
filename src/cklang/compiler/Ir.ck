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

fn row_off(i: Int) -> Int = i * INSTR_SIZE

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

fn append(ir: Region, r: IrRes, ins: Instr) -> IrRes =
   IrRes { n: put(ir, r.n, ins), text: r.text + size_of(ins.op) }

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

fn flush(ir: Region, n: Int, out: Region, at: Int) -> Int {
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
// signed reading exists for), and the return.
const CELL_ADDR: Int = 4198400;
const CELL_REL: Int = 0 - 9;
const CELL_ROWS: Int = 4;

fn build_cell_stream(ir: Region) -> IrRes {
   let r0 = IrRes { n: 0, text: 0 };
   let r1 = append(ir, r0, Instr { op: OP_IMM_RAX, a: 7, b: 0, c: 0 });
   let r2 = append(ir, r1, Instr { op: OP_STORE_RAX, a: CELL_ADDR, b: 0, c: 0 });
   let r3 = append(ir, r2, Instr { op: OP_JMP, a: CELL_REL, b: 0, c: 0 });
   append(ir, r3, Instr { op: OP_RET, a: 0, b: 0, c: 0 })
}

fn lay_cell_stream_directly(out: Region) -> Int {
   let a1 = Emit::imm_rax(out, 0, 7);
   let a2 = Emit::store_rax(out, a1, CELL_ADDR);
   let a3 = Emit::jmp(out, a2, CELL_REL);
   Emit::ret(out, a3)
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
   Assert::check(built.n == CELL_ROWS, "four rows stood in the stream");
   Bytes::put(walked, built.text, 171::u8);    // past what the totals declare
   let after = flush(ir, built.n, walked, 0);
   let laid = lay_cell_stream_directly(direct);

   Assert::check(after == laid, "the walk ends where the encoders end");
   Assert::check(after == built.text, "and where the totals said it would");
   Assert::check(Bytes::byte_eq(walked, direct, after), "byte for byte, the same image");
   Assert::check(Bytes::at(walked, built.text) == 171::u8, "the walk wrote no byte past its declared length");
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
   let sum = (size_of(OP_IMM_RAX) + size_of(OP_STORE_RAX)) + (size_of(OP_JMP) + size_of(OP_RET));
   Assert::check(built.text == sum, "the totals are Σ size_of over the rows");
   Assert::check(flush(ir, built.n, walked, 0) == sum, "and Σ is what the walk laid");
   Floor::munmap(base, TRIPLE);
}

test fn the_envelope_is_the_composed_sum() -> Unit {
   Assert::check(A_OFF == Emit::I64_SIZE, "the row's fields are value words apart");
   Assert::check(INSTR_SIZE == 4 * Emit::I64_SIZE, "the stride is the record's four fields");
   Assert::check(C_OFF + Emit::I64_SIZE == INSTR_SIZE, "and nothing stands past the last field");
   Assert::check(MAX_INSTRS == (C_INSTR * Lexer::MAX_SOURCE) + (1 + Table::MAX_FNS),
      "the envelope is the amortized rows plus the exit and one ret per fn");
   Assert::check(MAX_INSTRS == 196617, "the literal the `while<N>` grammar demands is that same number");
   Assert::check(IR_MAX == MAX_INSTRS * INSTR_SIZE, "the field is the envelope at the row stride");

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
