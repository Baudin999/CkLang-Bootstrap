// StdioConsole.ck — the provider of `Console` every program has. `line` writes the text's bytes and a line break, 10,
// to standard output through the Floor leaf `write`, in one write. `read` reads standard input one byte at a time
// through the Floor leaf `read` into the caller's string, up to the line break, which it reads and keeps out of the
// string; it holds no state of its own, so a byte it read is never read again. A line longer than the string fills it no
// further: `read` empties it, reads the rest of the line and its line break and throws them away, and answers
// `LineTooLong`. The end of the input, or a read the kernel refuses, ends a line as a line break does. A write the kernel
// refuses or cuts short is not made again: `line` answers nothing.
//
// A test's run calls its mock instead. Its `line` keeps each line in `lines`, so a test reads what the code under test
// wrote as `StdioConsole::mock.lines`; it keeps the first 16 lines, and a line past them finds `lines` full and is not
// kept. Its `read` takes the lines a test fed it with `StdioConsole::mock.feed(line)`, one a read, in the order they
// were fed, and answers `EndOfInput` once it took them all; a line longer than the caller's string answers
// `LineTooLong`, and the next read takes the next line. It keeps the first 16 lines fed, and a line past them finds
// `input` full and is not kept.

mod StdioConsole provides Console

mock {
   let mut lines: List<String, 16> = [];
   let mut input: List<String, 16> = [];
   let mut taken: Int = 0;

   fn line(text: String) -> Unit {
      match lines.append([text]) {
      | Unit => {}
      | CollectionFull => {}
      }
   }

   fn read(mut into: String<size: n>) -> Unit or EndOfInput or LineTooLong {
      into.clear();
      let at: Int = taken;
      if at >= input.len() {
         EndOfInput
      } else {
         mut taken with at + 1;
         match input[at] {
         | Some(fed) => match into.append(fed) {
            | Unit => {}
            | CollectionFull => LineTooLong { size: into.len() }
            }
         | None => EndOfInput
         }
      }
   }

   fn feed(fed: String) -> Unit {
      match input.append([fed]) {
      | Unit => {}
      | CollectionFull => {}
      }
   }
}

// The bytes of a line written: the text, a `String`, whose 64 bytes Types.ck sets, and the line break, so the longest
// text and its break always fit, and neither append finds `written` full.
const line_bytes: Int = 65;

// The most passes a read makes, one a byte: one for each slot of the longest string, whose size is a `Size` and so at
// most 65535, and the line break or the first byte past the string. `while<n>` would bound it by the string's own size,
// but a read makes n + 1 passes, and a bound is a name or a number: `while<n + 1>` does not parse.
const line_reach: Int = 65536;

// The line break, which ends a line read.
const line_break: byte = 10;

fn line(text: String) -> Unit {
   let mut written: String<line_bytes> = [];
   match written.append(text) {
   | Unit => {}
   | CollectionFull => {}
   }
   match written.append([line_break]) {
   | Unit => {}
   | CollectionFull => {}
   }
   match Floor::write(Floor::standardOutput, written) {
   | Int => {}
   | Errno => {}
   }
}

fn read(mut into: String<size: n>) -> Unit or EndOfInput or LineTooLong {
   into.clear();
   let mut next: String<1> = [];
   let mut more: Bool = took(next);
   if !more {
      EndOfInput
   } else {
      let mut fits: Bool = true;
      while<line_reach> more && fits && next != [line_break] {
         match into.append(next) {
         | Unit => {
            mut more with took(next);
         }
         | CollectionFull => {
            mut fits with false;
         }
         }
      }
      if fits {
         // The line fits, and the loop wrote it into `into`: the read answers Unit, the value of this empty block.
      } else {
         into.clear();
         Floor::repeat(skipped);
         LineTooLong { size: into.len() }
      }
   }
}

// The next byte of standard input read into `next`, emptied first: true when the kernel read one, false at the end of
// the input or when it refuses the read.
fn took(mut next: String<size: 1>) -> Bool {
   next.clear();
   match Floor::read(Floor::standardInput, next) {
   | n: Int => n == 1
   | Errno => false
   }
}

// One byte of the rest of a line too long, read and thrown away: true while more of the line is left, false once it
// read the line break or found the end of the input.
fn skipped() -> Bool {
   let mut next: String<1> = [];
   took(next) && next != [line_break]
}
