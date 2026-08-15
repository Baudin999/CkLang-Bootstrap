mod Elf

// The ELF64 emitter for the one program shape this compiler compiles: a
// freestanding x86-64 Linux executable whose text is `mov edi, imm32;
// mov eax, 60; syscall` — exit with the immediate. The file is a FIXED
// record (Law 1): every offset and every size below is a commented
// constant the compiler computed from the ELF64 law; nothing is measured
// at run time. Emission is bytes through `Bytes::put` over a caller-carved
// region of the program plex — no allocation here, ever.
//
// File image, FILE_SIZE bytes total:
//    0 ..  EHDR_SIZE              ELF header
//    EHDR_SIZE .. TEXT_OFF        one program header (PHDR_SIZE bytes)
//    TEXT_OFF  .. FILE_SIZE       text (TEXT_SIZE bytes, three instructions)
//
// Load law: one PT_LOAD at VADDR covering the whole file; ENTRY = VADDR +
// TEXT_OFF (the text's file offset IS its vaddr offset — one segment, no
// relocation). Every number below is a `const` the compiler folds (Law 1).
//
// The INPUT image is the same record with a second program header, and its
// headers are all this module writes — Emit.ck lays the text after them:
//    0 ..  EHDR_SIZE              ELF header, e_phnum = 2
//    EHDR_SIZE .. 120             the text's PT_LOAD (PHDR_SIZE bytes)
//    120 .. TEXT_OFF2             the plex's PT_LOAD (PHDR_SIZE bytes)
//    TEXT_OFF2 ..                 text
// Its second load law: a PT_LOAD at DATA_VADDR whose file size is 0 and
// whose memory size is the program plex — the kernel presents it zeroed, so
// the plex is reserved before the program starts and never grows (Law 1).
// ENTRY2 = VADDR + TEXT_OFF2, by the same offset-is-vaddr-offset law.

const EHDR_SIZE: Int = 64;                 // sizeof(Elf64_Ehdr)
const PHDR_SIZE: Int = 56;                 // sizeof(Elf64_Phdr)
const TEXT_OFF: Int = EHDR_SIZE + PHDR_SIZE;
const TEXT_SIZE: Int = 12;                 // mov edi imm32 · mov eax imm32 · syscall
const VADDR: Int = 4194304;                // 0x400000, the load address
const ENTRY: Int = VADDR + TEXT_OFF;       // 0x400078
const ENTRY2: Int = VADDR + TEXT_OFF2;     // 0x4000b0, the input image's entry
const PAGE: Int = 4096;                    // p_align

// ── little-endian field writers ───────────────────────────────────────────
// Each byte is `(v / 256^k) % 256` — exact by construction (Law 4: the
// `::u8` re-presents a value already < 256, nothing truncates).

fn put_u16(out: Region, at: Int, v: Int) -> Unit {
   Bytes::put(out, at, (v % 256)::u8);
   Bytes::put(out, at + 1, ((v / 256) % 256)::u8);
}

fn put_u32(out: Region, at: Int, v: Int) -> Unit {
   Bytes::put(out, at, (v % 256)::u8);
   Bytes::put(out, at + 1, ((v / 256) % 256)::u8);
   Bytes::put(out, at + 2, ((v / 65536) % 256)::u8);
   Bytes::put(out, at + 3, ((v / 16777216) % 256)::u8);
}

// A u64 field whose value fits the positive Int word (every field below
// does: the largest is the 0x400078 entry). High bytes are written, as
// zeros, from the same division law — over-cover is as wrong as
// under-cover (Law 4), so all eight bytes are stored, none assumed.
fn put_u64(out: Region, at: Int, v: Int) -> Unit {
   put_u32(out, at, v % 4294967296);
   put_u32(out, at + 4, v / 4294967296);
}

// ── the ELF header, written once ──────────────────────────────────────────

// The ELF64 header law, EHDR_SIZE bytes at offset 0. Both images below are
// the same 16 fields; the two that differ are the two parameters — the
// entry and the program-header count (Law 2: one declaration per number,
// so this record is spelled once and read twice).
fn put_ehdr(out: Region, entry: Int, phnum: Int) -> Unit {
   Bytes::put(out, 0, 127::u8);       //  0: EI_MAG0 0x7f
   Bytes::put(out, 1, 69::u8);        //  1: 'E'
   Bytes::put(out, 2, 76::u8);        //  2: 'L'
   Bytes::put(out, 3, 70::u8);        //  3: 'F'
   Bytes::put(out, 4, 2::u8);         //  4: EI_CLASS  = ELFCLASS64
   Bytes::put(out, 5, 1::u8);         //  5: EI_DATA   = ELFDATA2LSB
   Bytes::put(out, 6, 1::u8);         //  6: EI_VERSION = EV_CURRENT
   Bytes::put(out, 7, 0::u8);         //  7: EI_OSABI  = System V
   put_u64(out, 8, 0);                //  8..16: EI_PAD, eight zero bytes
   put_u16(out, 16, 2);               // 16: e_type    = ET_EXEC
   put_u16(out, 18, 62);              // 18: e_machine = EM_X86_64
   put_u32(out, 20, 1);               // 20: e_version = EV_CURRENT
   put_u64(out, 24, entry);           // 24: e_entry
   put_u64(out, 32, EHDR_SIZE);       // 32: e_phoff   = right after this header
   put_u64(out, 40, 0);               // 40: e_shoff   = 0 (no sections)
   put_u32(out, 48, 0);               // 48: e_flags
   put_u16(out, 52, EHDR_SIZE);       // 52: e_ehsize
   put_u16(out, 54, PHDR_SIZE);       // 54: e_phentsize
   put_u16(out, 56, phnum);           // 56: e_phnum   = the caller's segments
   put_u16(out, 58, 0);               // 58: e_shentsize (no sections)
   put_u16(out, 60, 0);               // 60: e_shnum
   put_u16(out, 62, 0);               // 62: e_shstrndx
}

// ── the emitter ───────────────────────────────────────────────────────────

// Emit the complete image for "exit with `code`" into `out` (the plex's
// ELF field, >= 132 bytes). `code` is the already-validated 0..=255 exit
// immediate. Returns the file size: 132, a constant.
fn emit_exit_elf(out: Region, code: Int) -> Int {
   // ── ELF header, EHDR_SIZE bytes at offset 0: one PT_LOAD ──
   put_ehdr(out, ENTRY, 1);
   // ── program header, PHDR_SIZE bytes at offset EHDR_SIZE ──
   put_u32(out, 64, 1);               // 64: p_type   = PT_LOAD
   put_u32(out, 68, 5);               // 68: p_flags  = R + X
   put_u64(out, 72, 0);               // 72: p_offset = whole file from 0
   put_u64(out, 80, VADDR);           // 80: p_vaddr
   put_u64(out, 88, VADDR);           // 88: p_paddr  = p_vaddr
   put_u64(out, 96, FILE_SIZE);       // 96: p_filesz = the whole image
   put_u64(out, 104, FILE_SIZE);      // 104: p_memsz  = p_filesz (no bss)
   put_u64(out, 112, PAGE);           // 112: p_align
   // ── text, TEXT_SIZE bytes at offset TEXT_OFF ──
   Bytes::put(out, 120, 191::u8);     // 120: bf — mov edi, imm32
   put_u32(out, 121, code);           // 121: the exit immediate
   Bytes::put(out, 125, 184::u8);     // 125: b8 — mov eax, imm32
   put_u32(out, 126, Emit::SYS_EXIT); // 126: mov eax, SYS_EXIT
   Bytes::put(out, 130, 15::u8);      // 130: 0f — syscall, byte one
   Bytes::put(out, 131, 5::u8);       // 131: 05 — syscall, byte two
   FILE_SIZE
}

// Emit the input image's headers: the same ELF header law as above with the
// input image's entry and its two program headers. The text's segment
// carries the file — headers and text — and the plex's segment carries no
// file bytes at all: `p_filesz` 0 against a `p_memsz` the compiler computed
// is the whole of the plex's reservation (Law 1). Returns TEXT_OFF2, where
// the text begins.
fn emit_input_headers(out: Region, text_size: Int, plex_size: Int) -> Int {
   // ── ELF header, EHDR_SIZE bytes at offset 0: the text and the plex ──
   put_ehdr(out, ENTRY2, 2);
   // ── the text's program header, PHDR_SIZE bytes at offset EHDR_SIZE ──
   put_u32(out, 64, 1);               // 64: p_type   = PT_LOAD
   put_u32(out, 68, 5);               // 68: p_flags  = R + X
   put_u64(out, 72, 0);               // 72: p_offset = whole file from 0
   put_u64(out, 80, VADDR);           // 80: p_vaddr
   put_u64(out, 88, VADDR);           // 88: p_paddr  = p_vaddr
   put_u64(out, 96, TEXT_OFF2 + text_size);   //  96: p_filesz = headers + text
   put_u64(out, 104, TEXT_OFF2 + text_size);  // 104: p_memsz  = p_filesz (no bss)
   put_u64(out, 112, PAGE);           // 112: p_align
   // ── the plex's program header, PHDR_SIZE bytes at offset 120 ──
   put_u32(out, 120, 1);              // 120: p_type   = PT_LOAD
   put_u32(out, 124, 6);              // 124: p_flags  = R + W
   put_u64(out, 128, 0);              // 128: p_offset (no file bytes to find)
   put_u64(out, 136, DATA_VADDR);     // 136: p_vaddr
   put_u64(out, 144, DATA_VADDR);     // 144: p_paddr  = p_vaddr
   put_u64(out, 152, 0);              // 152: p_filesz = nothing is read in
   put_u64(out, 160, plex_size);      // 160: p_memsz  = the whole plex, zeroed
   put_u64(out, 168, PAGE);           // 168: p_align
   TEXT_OFF2
}

// ── tests — the machine's word (Law 3) ────────────────────────────────────
// Each test carves its bytes from one fresh reservation and releases it —
// the same one-reservation discipline as the program plex.

test fn put_mirrors_at() -> Unit {
   let base = Floor::mmap(4096::usize);
   let r = Region { offset: base, size: 4096::usize };
   Bytes::put(r, 0, 42::u8);
   Bytes::put(r, 1, 7::u8);
   Assert::check(Bytes::at(r, 0) == 42::u8, "the byte written at 0 reads back");
   Assert::check(Bytes::at(r, 1) == 7::u8, "the neighbor holds its own byte");
   Bytes::put(r, 0, 9::u8);
   Assert::check(Bytes::at(r, 0) == 9::u8, "a second put overwrites");
   Assert::check(Bytes::at(r, 1) == 7::u8, "the overwrite touches one byte only");
   Floor::munmap(base, 4096::usize);
}

test fn le_writers_lay_bytes_low_first() -> Unit {
   let base = Floor::mmap(4096::usize);
   let r = Region { offset: base, size: 4096::usize };
   put_u16(r, 0, 62);                              // e_machine's value
   Assert::check(Bytes::at(r, 0) == 62::u8, "u16 low byte first");
   Assert::check(Bytes::at(r, 1) == 0::u8, "u16 high byte second");
   put_u32(r, 2, 4194424);                          // the entry, 0x00400078
   Assert::check(Bytes::at(r, 2) == 120::u8, "u32 byte 0 = 0x78");
   Assert::check(Bytes::at(r, 3) == 0::u8, "u32 byte 1 = 0x00");
   Assert::check(Bytes::at(r, 4) == 64::u8, "u32 byte 2 = 0x40");
   Assert::check(Bytes::at(r, 5) == 0::u8, "u32 byte 3 = 0x00");
   Floor::munmap(base, 4096::usize);
}

test fn the_image_is_the_fixed_elf_record() -> Unit {
   let base = Floor::mmap(4096::usize);
   let r = Region { offset: base, size: 4096::usize };
   let size = emit_exit_elf(r, 42);
   Assert::check(size == 132, "the image is exactly 132 bytes");
   Assert::check(Bytes::at(r, 0) == 127::u8, "magic byte 0 is 0x7f");
   Assert::check(Bytes::at(r, 1) == 69::u8, "magic byte 1 is E");
   Assert::check(Bytes::at(r, 4) == 2::u8, "class is ELFCLASS64");
   Assert::check(Bytes::at(r, 16) == 2::u8, "e_type is ET_EXEC");
   Assert::check(Bytes::at(r, 18) == 62::u8, "e_machine is EM_X86_64");
   Assert::check(Bytes::at(r, 24) == 120::u8, "entry low byte is 0x78");
   Assert::check(Bytes::at(r, 26) == 64::u8, "entry byte 2 is 0x40");
   Assert::check(Bytes::at(r, 120) == 191::u8, "text opens with mov edi");
   Assert::check(Bytes::at(r, 121) == 42::u8, "the exit immediate is the code");
   Assert::check(Bytes::at(r, 126) == 60::u8, "the syscall number is SYS_exit");
   Assert::check(Bytes::at(r, 130) == 15::u8, "text closes with syscall 0f");
   Assert::check(Bytes::at(r, 131) == 5::u8, "text closes with syscall 05");
   Floor::munmap(base, 4096::usize);
}

test fn the_input_image_is_the_two_segment_record() -> Unit {
   let base = Floor::mmap(4096::usize);
   let r = Region { offset: base, size: 4096::usize };
   let size = emit_input_headers(r, 57, 66560);
   Assert::check(size == 176, "the input headers are exactly 176 bytes");
   Assert::check(size == TEXT_OFF2, "the headers end where the text begins");
   Assert::check(Bytes::at(r, 0) == 127::u8, "magic byte 0 is 0x7f");
   Assert::check(Bytes::at(r, 1) == 69::u8, "magic byte 1 is E");
   Assert::check(Bytes::at(r, 4) == 2::u8, "class is ELFCLASS64");
   Assert::check(Bytes::at(r, 16) == 2::u8, "e_type is ET_EXEC");
   Assert::check(Bytes::at(r, 18) == 62::u8, "e_machine is EM_X86_64");
   Assert::check(Bytes::at(r, 56) == 2::u8, "e_phnum is 2 — the text and the plex");
   Assert::check(Bytes::at(r, 57) == 0::u8, "e_phnum's high byte is clear");
   Assert::check(Bytes::at(r, 24) == 176::u8, "entry low byte is 0xb0");
   Assert::check(Bytes::at(r, 25) == 0::u8, "entry byte 1 is 0x00");
   Assert::check(Bytes::at(r, 26) == 64::u8, "entry byte 2 is 0x40");
   Assert::check(Bytes::at(r, 27) == 0::u8, "entry byte 3 is 0x00");
   Assert::check(Bytes::at(r, 64) == 1::u8, "the text's segment is PT_LOAD");
   Assert::check(Bytes::at(r, 68) == 5::u8, "the text's segment is R + X");
   Assert::check(Bytes::at(r, 80) == 0::u8, "the text loads at 0x400000, byte 0");
   Assert::check(Bytes::at(r, 82) == 64::u8, "the text loads at 0x400000, byte 2");
   Assert::check(Bytes::at(r, 96) == 233::u8, "p_filesz is the headers plus the text");
   Assert::check(Bytes::at(r, 97) == 0::u8, "p_filesz's byte 1 is clear");
   Assert::check(Bytes::at(r, 104) == 233::u8, "p_memsz equals p_filesz — no bss here");
   Assert::check(Bytes::at(r, 112) == 0::u8, "p_align is 0x1000, byte 0");
   Assert::check(Bytes::at(r, 113) == 16::u8, "p_align is 0x1000, byte 1");
   Assert::check(Bytes::at(r, 176) == 0::u8, "no header byte reaches the text");
   Floor::munmap(base, 4096::usize);
}

test fn the_plex_segment_is_reserved_and_never_read() -> Unit {
   let base = Floor::mmap(4096::usize);
   let r = Region { offset: base, size: 4096::usize };
   emit_input_headers(r, 57, 66560);            // 66560 = 0x10400
   Assert::check(Bytes::at(r, 120) == 1::u8, "the plex's segment is PT_LOAD");
   Assert::check(Bytes::at(r, 124) == 6::u8, "the plex's segment is R + W");
   Assert::check(Bytes::at(r, 128) == 0::u8, "the plex has no file offset");
   Assert::check(Bytes::at(r, 136) == 0::u8, "the plex loads at 0x600000, byte 0");
   Assert::check(Bytes::at(r, 138) == 96::u8, "the plex loads at 0x600000, byte 2");
   Assert::check(Bytes::at(r, 144) == 0::u8, "p_paddr is p_vaddr, byte 0");
   Assert::check(Bytes::at(r, 146) == 96::u8, "p_paddr is p_vaddr, byte 2");
   Assert::check(Bytes::at(r, 152) == 0::u8, "p_filesz is 0, byte 0");
   Assert::check(Bytes::at(r, 153) == 0::u8, "p_filesz is 0, byte 1");
   Assert::check(Bytes::at(r, 159) == 0::u8, "p_filesz is 0 to its last byte");
   Assert::check(Bytes::at(r, 160) == 0::u8, "p_memsz is the plex's size, byte 0");
   Assert::check(Bytes::at(r, 161) == 4::u8, "p_memsz is the plex's size, byte 1");
   Assert::check(Bytes::at(r, 162) == 1::u8, "p_memsz is the plex's size, byte 2");
   Assert::check(Bytes::at(r, 163) == 0::u8, "p_memsz is the plex's size, byte 3");
   Assert::check(Bytes::at(r, 167) == 0::u8, "p_memsz's top byte is clear");
   Assert::check(Bytes::at(r, 169) == 16::u8, "the plex's p_align is 0x1000");
   Floor::munmap(base, 4096::usize);
}
