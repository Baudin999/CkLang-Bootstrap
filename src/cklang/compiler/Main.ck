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
//       0 .. MAX_SOURCE    source text        (Lexer's envelope, 65536)
//   MAX_SOURCE .. IR_BASE    ELF image          (Gen's ELF_MAX, exactly)
//      IR_BASE .. PLEX_SIZE  instruction stream (Ir's IR_MAX, exactly)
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
//                                        78  carve/read/index past
//                                            the envelope            (15)
//                                        79  record count > 4        (16)
//                                        80  field count > 4         (17)
//                                        81  store count > 4         (18)
//                                        82  list instantiations > 4 (19)
//                                        83  list bound outside
//                                            1..=16                  (20)

// The one reservation: the compiler computes it from the parts (Law 1).
// The ELF field is Gen's ELF_MAX — the two-segment headers plus the text
// envelope amortized over the source (Gen.ckh) — the carve follows the emitter,
// exact both directions (Law 4); when the emitter grows, the plex map
// moves WITH it, computed, never padded ahead of it. The pure 132-byte
// image is the degenerate resident of the same field.
// The stream field is Ir's IR_MAX — the three header words plus the
// instruction envelope at the row stride (Ir.ckh) — and it stands where the
// ELF field ends: IR_BASE is that prefix sum, the same Sigma-offset law the
// emitted program's own frames are carved by, never a number spelled twice.
const IR_BASE: Int = Lexer::MAX_SOURCE + Gen::ELF_MAX;
const PLEX_SIZE: Int = IR_BASE + Ir::IR_MAX;

fn close_plex(base: usize) -> Unit = Floor::munmap(base, (PLEX_SIZE)::usize)

fn compile(src_buf: Region, elf_buf: Region, ir_buf: Region, n: Int) -> Int {
   let out = Gen::compile(src_buf, n, elf_buf, ir_buf);
   if out.err != 0 {
      if out.err == 1 { 62 } else if out.err == 2 { 63 } else { 63 + out.err }
   } else {
      // O_WRONLY|O_CREAT|O_TRUNC = 1 + 64 + 512 = 577; mode 0o755 = 493.
      let ofd = Floor::openat(-100, "a.out"::String, 577, 493);
      if ofd < 0 { 61 }
      else {
         Floor::write_bytes(ofd, elf_buf, out.size);
         Floor::close(ofd);
         0
      }
   }
}

// The compile itself. It was `fn main` until this program declared an instance;
// the entry below is now the two lines that bracket it, and this is the body
// they bracket — unchanged, one verdict out of every arm.
fn compile_input() -> Int {
   let base = Floor::mmap((PLEX_SIZE)::usize);
   let src_buf = Region { offset: base, size: (Lexer::MAX_SOURCE)::usize };
   let elf_buf = Region { offset: base + (Lexer::MAX_SOURCE)::usize, size: (Gen::ELF_MAX)::usize };
   let ir_buf = Region { offset: base + (IR_BASE)::usize, size: (Ir::IR_MAX)::usize };
   // AT_FDCWD = -100; O_RDONLY = 0.
   let fd = Floor::openat(-100, "input.ck"::String, 0, 0);
   if fd < 0 { close_plex(base); 65 }
   else {
      let n = Floor::read_bytes(fd, src_buf, Lexer::MAX_SOURCE);
      Floor::close(fd);
      if n < 0 { close_plex(base); 65 }
      else if n >= Lexer::MAX_SOURCE { close_plex(base); 64 }   // the envelope, refused exactly
      else {
         let verdict = compile(src_buf, elf_buf, ir_buf, n::Int);
         close_plex(base);
         verdict
      }
   }
}

// THE ENTRY, and the whole of what declaring an instance added to this page.
// This program boots one `CountActor` seat before it runs (Program.ck), and a
// registered provider that nothing stops keeps its program alive forever —
// program exit IS the registry emptying (§3a). Owner ruling #39 names who ends
// it: "whoever owns the run kills its providers when done." This entry owns the
// run, so this entry kills the seat, on EVERY path — which is why the verdict is
// bound first and returned after, rather than each arm returning its own.
fn main() -> Int {
   let verdict = compile_input();
   Seat::halt();
   verdict
}
