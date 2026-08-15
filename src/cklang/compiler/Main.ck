mod Main

// ckc.ck — the self-hosted compiler's first vertical slice. Reads the one
// module file `input.ck` from the working directory, recognizes the one
// accepted shape (`mod Main` / `fn main() -> Int { <literal> }`), and
// emits `a.out`: a freestanding ELF64 that exits with the literal.
//
// THE PROGRAM PLEX (Law 1): all memory is ONE reservation made when the
// program starts, sized by the commented constants below, carved at
// constant offsets, released as one thing at every exit. It is a fixed
// record, not an allocator: no per-call acquire, no cursor, no growth.
//
//       0 .. 65536   source text   (the Lexer::MAX_SOURCE envelope)
//   65536 .. 66048   ELF image     (512-byte carve; the emitted file is 132)
//   ─────────────────
//   total reservation: 66048 bytes
//
// Exit codes of THIS driver (the compiled program's own exit is the
// literal): 0 emitted · 61 output unwritable · 62 shape refused ·
// 63 literal outside 0..=255 · 64 source exceeds the envelope ·
// 65 input unreadable.

fn close_plex(base: usize) -> Unit = Floor::munmap(base, 66048::usize)

fn compile(src_buf: Region, elf_buf: Region, n: Int) -> Int {
   let out = Recognize::recognize(src_buf, n);
   if !out.ok {
      if out.err == 2 { 63 } else { 62 }
   } else {
      let size = Elf::emit_exit_elf(elf_buf, out.value);
      // O_WRONLY|O_CREAT|O_TRUNC = 1 + 64 + 512 = 577; mode 0o755 = 493.
      let ofd = Floor::openat(-100, "a.out"::String, 577, 493);
      if ofd < 0 { 61 }
      else {
         Floor::write_bytes(ofd, elf_buf, size);
         Floor::close(ofd);
         0
      }
   }
}

fn main() -> Int {
   let base = Floor::mmap(66048::usize);
   let src_buf = Region { offset: base, size: 65536::usize };
   let elf_buf = Region { offset: base + 65536::usize, size: 512::usize };
   // AT_FDCWD = -100; O_RDONLY = 0.
   let fd = Floor::openat(-100, "input.ck"::String, 0, 0);
   if fd < 0 { close_plex(base); 65 }
   else {
      let n = Floor::read_bytes(fd, src_buf, 65536);
      Floor::close(fd);
      if n < 0 { close_plex(base); 65 }
      else if n >= 65536 { close_plex(base); 64 }   // the envelope, refused exactly
      else {
         let verdict = compile(src_buf, elf_buf, n::Int);
         close_plex(base);
         verdict
      }
   }
}
