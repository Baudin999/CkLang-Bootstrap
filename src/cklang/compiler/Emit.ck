mod Emit

// Emit — impl: the x86-64 encoders the input vertical lays into the image.
// Every instruction here has ONE encoding and ONE length, both computed by
// the compiler from this source (Law 1): there is no short form chosen from
// a value's magnitude, no alignment padding, no relaxation pass. A caller
// that knows where an instruction starts knows where the next one starts,
// which is what makes a rel32 a number and not a measurement.
//
// The register discipline is the whole machine model: `rax` carries the
// value under construction, `rcx` the second operand, `rdx` only what a
// divide or a syscall puts there. Nothing is allocated, so nothing chooses.
//
// The bytes below are decimal, each commented with the hex the manual
// spells — the same law Elf.ck writes its record under.

const REX_W: u8 = 72;              // 48 — the 64-bit operand prefix
const SYS_READ: Int = 0;           // the Linux read syscall number

// ── the two byte-laws ─────────────────────────────────────────────────────
// Byte k of a two's-complement field is `(v >> 8k) & 255`: the shift is
// arithmetic on a signed word, so a negative `v` fills with sign bits and
// the mask re-presents each byte exactly — nothing truncates in either
// direction (Law 4).

fn put_i32(out: Region, at: Int, v: Int) -> Int {
   Bytes::put(out, at, (v & 255)::u8);
   Bytes::put(out, at + 1, ((v >> 8) & 255)::u8);
   Bytes::put(out, at + 2, ((v >> 16) & 255)::u8);
   Bytes::put(out, at + 3, ((v >> 24) & 255)::u8);
   at + I32_SIZE
}

fn put_i64(out: Region, at: Int, v: Int) -> Int {
   Bytes::put(out, at, (v & 255)::u8);
   Bytes::put(out, at + 1, ((v >> 8) & 255)::u8);
   Bytes::put(out, at + 2, ((v >> 16) & 255)::u8);
   Bytes::put(out, at + 3, ((v >> 24) & 255)::u8);
   Bytes::put(out, at + 4, ((v >> 32) & 255)::u8);
   Bytes::put(out, at + 5, ((v >> 40) & 255)::u8);
   Bytes::put(out, at + 6, ((v >> 48) & 255)::u8);
   Bytes::put(out, at + 7, ((v >> 56) & 255)::u8);
   at + I64_SIZE
}

// ── memory over absolute addresses ────────────────────────────────────────
// modrm names the register and the SIB byte 37 (0x25) says "no base, no
// index, a disp32" — the address IS the displacement, a compile-time
// number.

fn load_rax(out: Region, at: Int, addr: Int) -> Int {
   Bytes::put(out, at, REX_W);
   Bytes::put(out, at + 1, 139::u8);  // 8b — mov r64, r/m64
   Bytes::put(out, at + 2, 4::u8);    // 04 — modrm: rax, SIB follows
   Bytes::put(out, at + 3, 37::u8);   // 25 — SIB: disp32 only
   put_i32(out, at + 4, addr)
}

fn load_rcx(out: Region, at: Int, addr: Int) -> Int {
   Bytes::put(out, at, REX_W);
   Bytes::put(out, at + 1, 139::u8);  // 8b — mov r64, r/m64
   Bytes::put(out, at + 2, 12::u8);   // 0c — modrm: rcx, SIB follows
   Bytes::put(out, at + 3, 37::u8);   // 25 — SIB: disp32 only
   put_i32(out, at + 4, addr)
}

fn loadb_rax(out: Region, at: Int, addr: Int) -> Int {
   Bytes::put(out, at, REX_W);
   Bytes::put(out, at + 1, 15::u8);   // 0f — the two-byte opcode escape
   Bytes::put(out, at + 2, 182::u8);  // b6 — movzx r64, r/m8
   Bytes::put(out, at + 3, 4::u8);    // 04 — modrm: rax, SIB follows
   Bytes::put(out, at + 4, 37::u8);   // 25 — SIB: disp32 only
   put_i32(out, at + 5, addr)
}

fn store_rax(out: Region, at: Int, addr: Int) -> Int {
   Bytes::put(out, at, REX_W);
   Bytes::put(out, at + 1, 137::u8);  // 89 — mov r/m64, r64
   Bytes::put(out, at + 2, 4::u8);    // 04 — modrm: rax, SIB follows
   Bytes::put(out, at + 3, 37::u8);   // 25 — SIB: disp32 only
   put_i32(out, at + 4, addr)
}

// ── immediates ────────────────────────────────────────────────────────────
// One shape, five registers: the opcode 184 (0xb8) plus the register's
// number, then the full imm64.

fn imm_reg(out: Region, at: Int, opcode: Int, v: Int) -> Int {
   Bytes::put(out, at, REX_W);
   Bytes::put(out, at + 1, opcode::u8);
   put_i64(out, at + 2, v)
}

fn imm_rax(out: Region, at: Int, v: Int) -> Int = imm_reg(out, at, 184, v)  // b8

fn imm_rcx(out: Region, at: Int, v: Int) -> Int = imm_reg(out, at, 185, v)  // b9

fn imm_rdi(out: Region, at: Int, v: Int) -> Int = imm_reg(out, at, 191, v)  // bf

fn imm_rsi(out: Region, at: Int, v: Int) -> Int = imm_reg(out, at, 190, v)  // be

fn imm_rdx(out: Region, at: Int, v: Int) -> Int = imm_reg(out, at, 186, v)  // ba

// ── the register algebra ──────────────────────────────────────────────────
// The two-register form is REX.W, one opcode, one modrm; the modrm 200
// (0xc8) reads "rcx into rax" for every one of them.

fn alu(out: Region, at: Int, opcode: Int, modrm: Int) -> Int {
   Bytes::put(out, at, REX_W);
   Bytes::put(out, at + 1, opcode::u8);
   Bytes::put(out, at + 2, modrm::u8);
   at + ALU_SIZE
}

fn rcx_from_rax(out: Region, at: Int) -> Int = alu(out, at, 137, 193)  // 89 c1

fn add_rcx(out: Region, at: Int) -> Int = alu(out, at, 1, 200)         // 01 c8

fn sub_rcx(out: Region, at: Int) -> Int = alu(out, at, 41, 200)        // 29 c8

fn mul_rcx(out: Region, at: Int) -> Int {
   Bytes::put(out, at, REX_W);
   Bytes::put(out, at + 1, 15::u8);   // 0f — the two-byte opcode escape
   Bytes::put(out, at + 2, 175::u8);  // af — imul r64, r/m64
   Bytes::put(out, at + 3, 193::u8);  // c1 — modrm: rax, rcx
   at + MUL_SIZE
}

// The divide reads a 128-bit dividend, so the value's sign must first fill
// rdx: exactness both directions (Law 4) is the sign-extend, not a mask.
fn cqo(out: Region, at: Int) -> Int {
   Bytes::put(out, at, REX_W);
   Bytes::put(out, at + 1, 153::u8);  // 99 — cqo
   at + CQO_SIZE
}

fn div_quot(out: Region, at: Int) -> Int {
   let after_cqo = cqo(out, at);
   alu(out, after_cqo, 247, 249)      // f7 f9 — idiv rcx
}

fn div_rem(out: Region, at: Int) -> Int {
   let after_div = div_quot(out, at);
   alu(out, after_div, 137, 208)      // 89 d0 — mov rax, rdx
}

fn not01(out: Region, at: Int) -> Int {
   Bytes::put(out, at, REX_W);
   Bytes::put(out, at + 1, 131::u8);  // 83 — the group-1 imm8 form
   Bytes::put(out, at + 2, 240::u8);  // f0 — modrm: xor, rax
   Bytes::put(out, at + 3, 1::u8);    // 01 — the one bit a truth is
   at + NOT01_SIZE
}

// ── comparison ────────────────────────────────────────────────────────────
// Eval's code table, read as Eval publishes it: 1 lt, 2 le, 3 gt, 4 ge,
// 5 eq, 6 ne. A code outside that table is no comparison and gets no
// opcode — the byte 0, which is not a setcc.

fn setcc_op(code: Int) -> Int {
   if code == 1 { 156 }              // 9c — setl
   else if code == 2 { 158 }         // 9e — setle
   else if code == 3 { 159 }         // 9f — setg
   else if code == 4 { 157 }         // 9d — setge
   else if code == 5 { 148 }         // 94 — sete
   else if code == 6 { 149 }         // 95 — setne
   else { 0 }
}

fn cmp_set(out: Region, at: Int, code: Int) -> Int {
   let after_cmp = alu(out, at, 57, 200);       // 39 c8 — cmp rax, rcx
   Bytes::put(out, after_cmp, 15::u8);          // 0f — the opcode escape
   Bytes::put(out, after_cmp + 1, setcc_op(code)::u8);
   Bytes::put(out, after_cmp + 2, 193::u8);     // c1 — modrm: cl
   let after_set = after_cmp + SETCC_SIZE;
   Bytes::put(out, after_set, REX_W);
   Bytes::put(out, after_set + 1, 15::u8);      // 0f — the opcode escape
   Bytes::put(out, after_set + 2, 182::u8);     // b6 — movzx r64, r/m8
   Bytes::put(out, after_set + 3, 193::u8);     // c1 — modrm: rax, cl
   after_set + MOVZX_SIZE
}

// ── control flow ──────────────────────────────────────────────────────────
// Every displacement counts from the position after the instruction, which
// is the position these encoders return: the caller's arithmetic and the
// machine's are the same arithmetic.

fn test_rax(out: Region, at: Int) -> Int = alu(out, at, 133, 192)  // 85 c0

fn jcc(out: Region, at: Int, opcode: Int, rel: Int) -> Int {
   Bytes::put(out, at, 15::u8);       // 0f — the opcode escape
   Bytes::put(out, at + 1, opcode::u8);
   put_i32(out, at + 2, rel)
}

fn jz(out: Region, at: Int, rel: Int) -> Int = jcc(out, at, 132, rel)   // 84

fn jnz(out: Region, at: Int, rel: Int) -> Int = jcc(out, at, 133, rel)  // 85

fn jmp(out: Region, at: Int, rel: Int) -> Int {
   Bytes::put(out, at, 233::u8);      // e9 — jmp rel32
   put_i32(out, at + 1, rel)
}

fn call(out: Region, at: Int, rel: Int) -> Int {
   Bytes::put(out, at, 232::u8);      // e8 — call rel32
   put_i32(out, at + 1, rel)
}

fn ret(out: Region, at: Int) -> Int {
   Bytes::put(out, at, 195::u8);      // c3 — ret
   at + RET_SIZE
}

fn syscall2(out: Region, at: Int) -> Int {
   Bytes::put(out, at, 15::u8);       // 0f — syscall, byte one
   Bytes::put(out, at + 1, 5::u8);    // 05 — syscall, byte two
   at + SYSCALL_SIZE
}

// ── the two composed sequences ────────────────────────────────────────────
// Each is its parts threaded through `at`, so its length is their lengths
// summed by construction — the READ_SIZE / EXIT_RAX_SIZE consts state the
// same sum, and the tests hold the two statements against each other.

fn emit_read(out: Region, at: Int, fd: Int, buf_addr: Int, len: Int) -> Int {
   let after_fd = imm_rdi(out, at, fd);
   let after_buf = imm_rsi(out, after_fd, buf_addr);
   let after_len = imm_rdx(out, after_buf, len);
   let after_nr = imm_rax(out, after_len, SYS_READ);
   syscall2(out, after_nr)
}

fn emit_exit_rax(out: Region, at: Int) -> Int {
   let after_mov = alu(out, at, 137, 199);      // 89 c7 — mov rdi, rax
   let after_nr = imm_rax(out, after_mov, SYS_EXIT);
   syscall2(out, after_nr)
}

// ── tests — the machine's word (Law 3) ────────────────────────────────────
// Each test carves its bytes from one fresh reservation and releases it —
// the same one-reservation discipline as the program plex. Every test
// asserts BOTH the bytes laid and the position returned: a length declared
// and not laid is as wrong as a byte laid and not declared (Law 4).

const SCRATCH: usize = 4096;         // the one reservation a byte-law test needs

test fn put_i32_lays_twos_complement() -> Unit {
   let base = Floor::mmap(SCRATCH);
   let r = Region { offset: base, size: SCRATCH };
   let after = put_i32(r, 0, 0);
   Assert::check(after == I32_SIZE, "put_i32 returns the position after four bytes");
   Assert::check(Bytes::at(r, 0) == 0::u8, "zero's byte 0");
   Assert::check(Bytes::at(r, 3) == 0::u8, "zero's byte 3");
   put_i32(r, 0, 1);
   Assert::check(Bytes::at(r, 0) == 1::u8, "one is low byte first");
   Assert::check(Bytes::at(r, 1) == 0::u8, "one's byte 1 is zero");
   put_i32(r, 0, 0 - 1);
   Assert::check(Bytes::at(r, 0) == 255::u8, "minus one is all ones, byte 0");
   Assert::check(Bytes::at(r, 1) == 255::u8, "minus one is all ones, byte 1");
   Assert::check(Bytes::at(r, 2) == 255::u8, "minus one is all ones, byte 2");
   Assert::check(Bytes::at(r, 3) == 255::u8, "minus one is all ones, byte 3");
   put_i32(r, 0, 255);
   Assert::check(Bytes::at(r, 0) == 255::u8, "255 fills byte 0");
   Assert::check(Bytes::at(r, 1) == 0::u8, "255 leaves byte 1 clear");
   put_i32(r, 0, 0 - 256);
   Assert::check(Bytes::at(r, 0) == 0::u8, "minus 256 clears byte 0");
   Assert::check(Bytes::at(r, 1) == 255::u8, "minus 256 borrows into byte 1");
   Assert::check(Bytes::at(r, 3) == 255::u8, "minus 256 keeps the sign in byte 3");
   put_i32(r, 0, 305419896);                       // 0x12345678
   Assert::check(Bytes::at(r, 0) == 120::u8, "0x12345678 byte 0 is 0x78");
   Assert::check(Bytes::at(r, 1) == 86::u8, "0x12345678 byte 1 is 0x56");
   Assert::check(Bytes::at(r, 2) == 52::u8, "0x12345678 byte 2 is 0x34");
   Assert::check(Bytes::at(r, 3) == 18::u8, "0x12345678 byte 3 is 0x12");
   put_i32(r, 0, 0 - 2147483648);                  // the most negative rel32
   Assert::check(Bytes::at(r, 0) == 0::u8, "the least rel32 is 00");
   Assert::check(Bytes::at(r, 2) == 0::u8, "the least rel32 is 00 00");
   Assert::check(Bytes::at(r, 3) == 128::u8, "the least rel32 tops with 0x80");
   put_i32(r, 0, 2147483647);                      // the greatest rel32
   Assert::check(Bytes::at(r, 0) == 255::u8, "the greatest rel32 is ff");
   Assert::check(Bytes::at(r, 3) == 127::u8, "the greatest rel32 tops with 0x7f");
   Floor::munmap(base, SCRATCH);
}

test fn put_i64_lays_twos_complement() -> Unit {
   let base = Floor::mmap(SCRATCH);
   let r = Region { offset: base, size: SCRATCH };
   let after = put_i64(r, 0, 0);
   Assert::check(after == I64_SIZE, "put_i64 returns the position after eight bytes");
   Assert::check(Bytes::at(r, 7) == 0::u8, "zero's top byte");
   put_i64(r, 0, 0 - 1);
   Assert::check(Bytes::at(r, 0) == 255::u8, "minus one, byte 0");
   Assert::check(Bytes::at(r, 4) == 255::u8, "minus one, byte 4");
   Assert::check(Bytes::at(r, 7) == 255::u8, "minus one, byte 7");
   put_i64(r, 0, 0 - 256);
   Assert::check(Bytes::at(r, 0) == 0::u8, "minus 256 clears byte 0");
   Assert::check(Bytes::at(r, 1) == 255::u8, "minus 256 borrows into byte 1");
   Assert::check(Bytes::at(r, 7) == 255::u8, "minus 256 keeps the sign in byte 7");
   put_i64(r, 0, 6291456);                         // 0x600000, the plex's vaddr
   Assert::check(Bytes::at(r, 0) == 0::u8, "0x600000 byte 0");
   Assert::check(Bytes::at(r, 1) == 0::u8, "0x600000 byte 1");
   Assert::check(Bytes::at(r, 2) == 96::u8, "0x600000 byte 2 is 0x60");
   Assert::check(Bytes::at(r, 3) == 0::u8, "0x600000 byte 3");
   Assert::check(Bytes::at(r, 7) == 0::u8, "0x600000 byte 7");
   put_i64(r, 0, 72057594037927936);               // 0x0100000000000000
   Assert::check(Bytes::at(r, 0) == 0::u8, "the top-byte value clears byte 0");
   Assert::check(Bytes::at(r, 7) == 1::u8, "the top-byte value reaches byte 7");
   put_i64(r, 0, 0 - 72057594037927936);
   Assert::check(Bytes::at(r, 0) == 0::u8, "its negation clears byte 0");
   Assert::check(Bytes::at(r, 7) == 255::u8, "its negation tops with 0xff");
   Floor::munmap(base, SCRATCH);
}

test fn absolute_memory_forms_carry_the_address() -> Unit {
   let base = Floor::mmap(SCRATCH);
   let r = Region { offset: base, size: SCRATCH };
   let after_load = load_rax(r, 0, 6291456);
   Assert::check(after_load == ABS_SIZE, "load_rax is ABS_SIZE bytes");
   Assert::check(Bytes::at(r, 0) == 72::u8, "load_rax opens with REX.W");
   Assert::check(Bytes::at(r, 1) == 139::u8, "load_rax is the 8b move");
   Assert::check(Bytes::at(r, 2) == 4::u8, "load_rax names rax");
   Assert::check(Bytes::at(r, 3) == 37::u8, "load_rax takes a disp32 only");
   Assert::check(Bytes::at(r, 6) == 96::u8, "load_rax carries the address's 0x60");
   let after_loadc = load_rcx(r, 0, 6291456);
   Assert::check(after_loadc == ABS_SIZE, "load_rcx is ABS_SIZE bytes");
   Assert::check(Bytes::at(r, 2) == 12::u8, "load_rcx names rcx");
   let after_loadb = loadb_rax(r, 0, 6291464);
   Assert::check(after_loadb == LOADB_SIZE, "loadb_rax is LOADB_SIZE bytes");
   Assert::check(Bytes::at(r, 1) == 15::u8, "loadb_rax escapes the opcode");
   Assert::check(Bytes::at(r, 2) == 182::u8, "loadb_rax is the b6 movzx");
   Assert::check(Bytes::at(r, 3) == 4::u8, "loadb_rax names rax");
   Assert::check(Bytes::at(r, 4) == 37::u8, "loadb_rax takes a disp32 only");
   Assert::check(Bytes::at(r, 5) == 8::u8, "loadb_rax carries the address's low byte");
   let after_store = store_rax(r, 0, 6291456);
   Assert::check(after_store == ABS_SIZE, "store_rax is ABS_SIZE bytes");
   Assert::check(Bytes::at(r, 1) == 137::u8, "store_rax is the 89 move");
   Assert::check(Bytes::at(r, 2) == 4::u8, "store_rax names rax");
   Floor::munmap(base, SCRATCH);
}

test fn immediates_are_the_full_word() -> Unit {
   let base = Floor::mmap(SCRATCH);
   let r = Region { offset: base, size: SCRATCH };
   let after = imm_rax(r, 0, 60);
   Assert::check(after == IMM_SIZE, "imm_rax is IMM_SIZE bytes");
   Assert::check(Bytes::at(r, 0) == 72::u8, "imm_rax opens with REX.W");
   Assert::check(Bytes::at(r, 1) == 184::u8, "imm_rax is the b8 form");
   Assert::check(Bytes::at(r, 2) == 60::u8, "imm_rax carries the value");
   Assert::check(Bytes::at(r, 9) == 0::u8, "imm_rax writes all eight value bytes");
   imm_rcx(r, 0, 0 - 1);
   Assert::check(Bytes::at(r, 1) == 185::u8, "imm_rcx is the b9 form");
   Assert::check(Bytes::at(r, 2) == 255::u8, "imm_rcx carries a negative value");
   Assert::check(Bytes::at(r, 9) == 255::u8, "the negative fills the top byte");
   imm_rdi(r, 0, 0);
   Assert::check(Bytes::at(r, 1) == 191::u8, "imm_rdi is the bf form");
   imm_rsi(r, 0, 6291456);
   Assert::check(Bytes::at(r, 1) == 190::u8, "imm_rsi is the be form");
   Assert::check(Bytes::at(r, 4) == 96::u8, "imm_rsi carries the plex address");
   let after_rdx = imm_rdx(r, 0, 16);
   Assert::check(after_rdx == IMM_SIZE, "imm_rdx is IMM_SIZE bytes");
   Assert::check(Bytes::at(r, 1) == 186::u8, "imm_rdx is the ba form");
   Assert::check(Bytes::at(r, 2) == 16::u8, "imm_rdx carries the length");
   Floor::munmap(base, SCRATCH);
}

test fn the_register_algebra_is_rax_and_rcx() -> Unit {
   let base = Floor::mmap(SCRATCH);
   let r = Region { offset: base, size: SCRATCH };
   let after_mov = rcx_from_rax(r, 0);
   Assert::check(after_mov == ALU_SIZE, "rcx_from_rax is ALU_SIZE bytes");
   Assert::check(Bytes::at(r, 0) == 72::u8, "the pair form opens with REX.W");
   Assert::check(Bytes::at(r, 1) == 137::u8, "rcx_from_rax is the 89 move");
   Assert::check(Bytes::at(r, 2) == 193::u8, "rcx_from_rax names rax into rcx");
   let after_add = add_rcx(r, 0);
   Assert::check(after_add == ALU_SIZE, "add_rcx is ALU_SIZE bytes");
   Assert::check(Bytes::at(r, 1) == 1::u8, "add_rcx is the 01 add");
   Assert::check(Bytes::at(r, 2) == 200::u8, "add_rcx names rcx into rax");
   let after_sub = sub_rcx(r, 0);
   Assert::check(after_sub == ALU_SIZE, "sub_rcx is ALU_SIZE bytes");
   Assert::check(Bytes::at(r, 1) == 41::u8, "sub_rcx is the 29 subtract");
   Assert::check(Bytes::at(r, 2) == 200::u8, "sub_rcx names rcx into rax");
   let after_mul = mul_rcx(r, 0);
   Assert::check(after_mul == MUL_SIZE, "mul_rcx is MUL_SIZE bytes");
   Assert::check(Bytes::at(r, 1) == 15::u8, "mul_rcx escapes the opcode");
   Assert::check(Bytes::at(r, 2) == 175::u8, "mul_rcx is the af multiply");
   Assert::check(Bytes::at(r, 3) == 193::u8, "mul_rcx names rcx into rax");
   let after_test = test_rax(r, 0);
   Assert::check(after_test == ALU_SIZE, "test_rax is ALU_SIZE bytes");
   Assert::check(Bytes::at(r, 1) == 133::u8, "test_rax is the 85 test");
   Assert::check(Bytes::at(r, 2) == 192::u8, "test_rax names rax against itself");
   let after_not = not01(r, 0);
   Assert::check(after_not == NOT01_SIZE, "not01 is NOT01_SIZE bytes");
   Assert::check(Bytes::at(r, 1) == 131::u8, "not01 is the 83 imm8 group");
   Assert::check(Bytes::at(r, 2) == 240::u8, "not01 names xor on rax");
   Assert::check(Bytes::at(r, 3) == 1::u8, "not01 flips the one bit a truth is");
   Floor::munmap(base, SCRATCH);
}

test fn the_divide_sign_extends_before_it_divides() -> Unit {
   let base = Floor::mmap(SCRATCH);
   let r = Region { offset: base, size: SCRATCH };
   let after_quot = div_quot(r, 0);
   Assert::check(after_quot == DIV_QUOT_SIZE, "div_quot is DIV_QUOT_SIZE bytes");
   Assert::check(Bytes::at(r, 0) == 72::u8, "the sign-extend opens with REX.W");
   Assert::check(Bytes::at(r, 1) == 153::u8, "the sign-extend is cqo");
   Assert::check(Bytes::at(r, 2) == 72::u8, "the divide opens with REX.W");
   Assert::check(Bytes::at(r, 3) == 247::u8, "the divide is the f7 group");
   Assert::check(Bytes::at(r, 4) == 249::u8, "the divide names rcx as divisor");
   let after_rem = div_rem(r, 0);
   Assert::check(after_rem == DIV_REM_SIZE, "div_rem is DIV_REM_SIZE bytes");
   Assert::check(Bytes::at(r, 1) == 153::u8, "div_rem sign-extends first too");
   Assert::check(Bytes::at(r, 5) == 72::u8, "the remainder move opens with REX.W");
   Assert::check(Bytes::at(r, 6) == 137::u8, "the remainder move is the 89 move");
   Assert::check(Bytes::at(r, 7) == 208::u8, "the remainder move names rdx into rax");
   Assert::check(DIV_REM_SIZE == DIV_QUOT_SIZE + ALU_SIZE, "the remainder is the quotient plus one move");
   Floor::munmap(base, SCRATCH);
}

test fn cmp_set_lays_evals_six_codes() -> Unit {
   let base = Floor::mmap(SCRATCH);
   let r = Region { offset: base, size: SCRATCH };
   let after = cmp_set(r, 0, 1);
   Assert::check(after == CMP_SET_SIZE, "cmp_set is CMP_SET_SIZE bytes");
   Assert::check(Bytes::at(r, 0) == 72::u8, "the compare opens with REX.W");
   Assert::check(Bytes::at(r, 1) == 57::u8, "the compare is the 39 cmp");
   Assert::check(Bytes::at(r, 2) == 200::u8, "the compare names rcx against rax");
   Assert::check(Bytes::at(r, 3) == 15::u8, "the set escapes the opcode");
   Assert::check(Bytes::at(r, 4) == 156::u8, "code 1 is setl");
   Assert::check(Bytes::at(r, 5) == 193::u8, "the set names cl");
   Assert::check(Bytes::at(r, 6) == 72::u8, "the widen opens with REX.W");
   Assert::check(Bytes::at(r, 7) == 15::u8, "the widen escapes the opcode");
   Assert::check(Bytes::at(r, 8) == 182::u8, "the widen is the b6 movzx");
   Assert::check(Bytes::at(r, 9) == 193::u8, "the widen names cl into rax");
   cmp_set(r, 0, 2);
   Assert::check(Bytes::at(r, 4) == 158::u8, "code 2 is setle");
   cmp_set(r, 0, 3);
   Assert::check(Bytes::at(r, 4) == 159::u8, "code 3 is setg");
   cmp_set(r, 0, 4);
   Assert::check(Bytes::at(r, 4) == 157::u8, "code 4 is setge");
   cmp_set(r, 0, 5);
   Assert::check(Bytes::at(r, 4) == 148::u8, "code 5 is sete");
   let after_ne = cmp_set(r, 0, 6);
   Assert::check(after_ne == CMP_SET_SIZE, "every code lays the same length");
   Assert::check(Bytes::at(r, 4) == 149::u8, "code 6 is setne");
   cmp_set(r, 0, 0);
   Assert::check(Bytes::at(r, 4) == 0::u8, "code 0 is no comparison and gets no setcc");
   Floor::munmap(base, SCRATCH);
}

test fn control_flow_counts_from_the_next_instruction() -> Unit {
   let base = Floor::mmap(SCRATCH);
   let r = Region { offset: base, size: SCRATCH };
   let after_jz = jz(r, 0, 15);
   Assert::check(after_jz == JCC_SIZE, "jz is JCC_SIZE bytes");
   Assert::check(Bytes::at(r, 0) == 15::u8, "jz escapes the opcode");
   Assert::check(Bytes::at(r, 1) == 132::u8, "jz is the 84 condition");
   Assert::check(Bytes::at(r, 2) == 15::u8, "jz carries its rel32");
   Assert::check(Bytes::at(r, 5) == 0::u8, "a positive rel32 has a clear top byte");
   let after_jnz = jnz(r, 0, 0 - 1);
   Assert::check(after_jnz == JCC_SIZE, "jnz is JCC_SIZE bytes");
   Assert::check(Bytes::at(r, 1) == 133::u8, "jnz is the 85 condition");
   Assert::check(Bytes::at(r, 2) == 255::u8, "a negative rel32 is two's complement");
   Assert::check(Bytes::at(r, 5) == 255::u8, "a negative rel32 keeps its sign");
   let after_jmp = jmp(r, 0, 32);
   Assert::check(after_jmp == JMP_SIZE, "jmp is JMP_SIZE bytes");
   Assert::check(Bytes::at(r, 0) == 233::u8, "jmp is the e9 form");
   Assert::check(Bytes::at(r, 1) == 32::u8, "jmp carries its rel32");
   let after_call = call(r, 0, 0 - 20);
   Assert::check(after_call == CALL_SIZE, "call is CALL_SIZE bytes");
   Assert::check(Bytes::at(r, 0) == 232::u8, "call is the e8 form");
   Assert::check(Bytes::at(r, 1) == 236::u8, "a backward call is a negative rel32");
   Assert::check(Bytes::at(r, 4) == 255::u8, "the backward rel32 keeps its sign");
   let after_ret = ret(r, 0);
   Assert::check(after_ret == RET_SIZE, "ret is RET_SIZE bytes");
   Assert::check(Bytes::at(r, 0) == 195::u8, "ret is the c3 form");
   let after_sys = syscall2(r, 0);
   Assert::check(after_sys == SYSCALL_SIZE, "syscall2 is SYSCALL_SIZE bytes");
   Assert::check(Bytes::at(r, 0) == 15::u8, "syscall opens 0f");
   Assert::check(Bytes::at(r, 1) == 5::u8, "syscall closes 05");
   Floor::munmap(base, SCRATCH);
}

test fn the_composed_sequences_are_their_parts() -> Unit {
   let base = Floor::mmap(SCRATCH);
   let r = Region { offset: base, size: SCRATCH };
   let after_read = emit_read(r, 0, 0, 6291456, 16);
   Assert::check(after_read == READ_SIZE, "emit_read is READ_SIZE bytes");
   Assert::check(READ_SIZE == (4 * IMM_SIZE) + SYSCALL_SIZE, "READ_SIZE is its parts summed");
   Assert::check(Bytes::at(r, 1) == 191::u8, "the descriptor goes to rdi");
   Assert::check(Bytes::at(r, 2) == 0::u8, "the descriptor is 0");
   Assert::check(Bytes::at(r, 11) == 190::u8, "the buffer goes to rsi");
   Assert::check(Bytes::at(r, 14) == 96::u8, "the buffer is the plex address");
   Assert::check(Bytes::at(r, 21) == 186::u8, "the length goes to rdx");
   Assert::check(Bytes::at(r, 22) == 16::u8, "the length is 16");
   Assert::check(Bytes::at(r, 31) == 184::u8, "the syscall number goes to rax");
   Assert::check(Bytes::at(r, 32) == 0::u8, "the read syscall number is 0");
   Assert::check(Bytes::at(r, 40) == 15::u8, "the read ends in a syscall, 0f");
   Assert::check(Bytes::at(r, 41) == 5::u8, "the read ends in a syscall, 05");
   let after_exit = emit_exit_rax(r, 0);
   Assert::check(after_exit == EXIT_RAX_SIZE, "emit_exit_rax is EXIT_RAX_SIZE bytes");
   Assert::check(EXIT_RAX_SIZE == (ALU_SIZE + IMM_SIZE) + SYSCALL_SIZE, "EXIT_RAX_SIZE is its parts summed");
   Assert::check(Bytes::at(r, 0) == 72::u8, "the status move opens with REX.W");
   Assert::check(Bytes::at(r, 1) == 137::u8, "the status move is the 89 move");
   Assert::check(Bytes::at(r, 2) == 199::u8, "the status move names rax into rdi");
   Assert::check(Bytes::at(r, 3) == 72::u8, "the syscall number opens with REX.W");
   Assert::check(Bytes::at(r, 4) == 184::u8, "the syscall number goes to rax");
   Assert::check(Bytes::at(r, 5) == 60::u8, "the exit syscall number is 60");
   Assert::check(Bytes::at(r, 13) == 15::u8, "the exit ends in a syscall, 0f");
   Assert::check(Bytes::at(r, 14) == 5::u8, "the exit ends in a syscall, 05");
   Floor::munmap(base, SCRATCH);
}

// The encoders' positions compose: laying a sequence and adding the consts
// are the same arithmetic, or a rel32 computed from the consts would point
// at a byte the emitter never reached.
test fn positions_thread_through_a_sequence() -> Unit {
   let base = Floor::mmap(SCRATCH);
   let r = Region { offset: base, size: SCRATCH };
   let a1 = imm_rax(r, 0, 6);
   let a2 = rcx_from_rax(r, a1);
   let a3 = imm_rax(r, a2, 7);
   let a4 = mul_rcx(r, a3);
   let a5 = emit_exit_rax(r, a4);
   Assert::check(a5 == (((IMM_SIZE + ALU_SIZE) + IMM_SIZE) + MUL_SIZE) + EXIT_RAX_SIZE,
      "the sequence's end is its instructions' lengths summed");
   Assert::check(Bytes::at(r, 0) == 72::u8, "the sequence opens with REX.W");
   Assert::check(Bytes::at(r, a4) == 72::u8, "the epilogue starts where the multiply ended");
   Assert::check(Bytes::at(r, a5 - 1) == 5::u8, "the sequence ends on the syscall's last byte");
   Floor::munmap(base, SCRATCH);
}
