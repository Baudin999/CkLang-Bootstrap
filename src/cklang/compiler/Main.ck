mod Main

// ckc.ck — the self-hosted compiler's first vertical slice. Reads the one
// module file `input.ck` from the working directory, recognizes the one
// accepted shape (`mod Main`, consts, then fns with one named `main`),
// folds the whole program to ONE number at compile time (Law 1), and emits
// `a.out`: a freestanding ELF64 that exits with that number.
//
// THE PROGRAM PLEX (Law 1): all memory is ONE reservation made when the
// program starts, sized by the DERIVED constants below — the compiler
// folds the sum; no number here is spelled twice — carved at constant
// offsets, released as one thing at every exit. It is a fixed record, not
// an allocator: no per-call acquire, no cursor, no growth.
//
//       0 .. MAX_SOURCE    source text  (Lexer's declared envelope, 65536)
//   MAX_SOURCE .. PLEX_SIZE ELF image   (ELF_CARVE bytes; the emitted
//                                        file is Elf's FILE_SIZE, 132)
//
// Exit codes of THIS driver (the compiled program's own exit is the number
// its source folds to). Codes 61/64/65 are the driver's own I/O and
// envelope verdicts; every other non-zero code is one Recognize err `e`
// rendered as 62 (e = 1), 63 (e = 2), or 63 + e (e >= 3), so the refusing
// law reads straight off the code:
//
//    0  emitted                          69  const cycle              (6)
//   61  output unwritable                70  const count > 8          (7)
//   62  shape refused             (1)    71  paren depth > 8          (8)
//   63  program value not 0..=255 (2)    72  duplicate name           (9)
//   64  source exceeds the envelope      73  call chain > 8          (10)
//   65  input unreadable                 74  call arity mismatch     (11)
//   66  value outside its width   (3)    75  fn count > 8            (12)
//   67  divisor is zero           (4)    76  param count > 4         (13)
//   68  Int overflow              (5)    77  let count > 4           (14)

// The ELF field's carve — one 512-byte field, >= Elf's 132-byte FILE_SIZE
// with room for the image to grow inside a stable plex map.
const ELF_CARVE: Int = 512;

// The one reservation: the compiler computes it from the parts (Law 1).
const PLEX_SIZE: Int = Lexer::MAX_SOURCE + ELF_CARVE;

fn close_plex(base: usize) -> Unit = Floor::munmap(base, (PLEX_SIZE)::usize)

fn compile(src_buf: Region, elf_buf: Region, n: Int) -> Int {
   let out = Recognize::recognize(src_buf, n);
   if !out.ok {
      if out.err == 1 { 62 } else if out.err == 2 { 63 } else { 63 + out.err }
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
   let base = Floor::mmap((PLEX_SIZE)::usize);
   let src_buf = Region { offset: base, size: (Lexer::MAX_SOURCE)::usize };
   let elf_buf = Region { offset: base + (Lexer::MAX_SOURCE)::usize, size: (ELF_CARVE)::usize };
   // AT_FDCWD = -100; O_RDONLY = 0.
   let fd = Floor::openat(-100, "input.ck"::String, 0, 0);
   if fd < 0 { close_plex(base); 65 }
   else {
      let n = Floor::read_bytes(fd, src_buf, Lexer::MAX_SOURCE);
      Floor::close(fd);
      if n < 0 { close_plex(base); 65 }
      else if n >= Lexer::MAX_SOURCE { close_plex(base); 64 }   // the envelope, refused exactly
      else {
         let verdict = compile(src_buf, elf_buf, n::Int);
         close_plex(base);
         verdict
      }
   }
}
