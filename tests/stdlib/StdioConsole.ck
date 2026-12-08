// StdioConsole.ck — the provider of `Console` every program has: `line` writes the text's bytes and a line break, 10,
// to stdout through the Floor leaf `stdout`, in one write. A test's run calls its mock instead, which keeps each line
// in `lines`, so a test reads what the code under test wrote as `StdioConsole::mock.lines`. The mock keeps the first
// 16 lines, and a line past them finds `lines` full and is not kept.

mod StdioConsole provides Console

mock {
   let mut lines: List<String, 16> = [];

   fn line(text: String) -> Unit {
      mut lines {
         match lines.append([text]) {
         | Unit => {}
         | CollectionFull => {}
         }
      }
   }
}

// The line written is the text, a `String`, whose 64 bytes Types.ck sets, and the line break: 65 bytes, so the
// longest text and its break always fit, and neither append finds `written` full. A size names no constant of a
// stdlib unit yet, so 65 is written out, and it follows `String`.
fn line(text: String) -> Unit {
   let mut written: String<65> = [];
   mut written {
      match written.append(text) {
      | Unit => {}
      | CollectionFull => {}
      }
      match written.append([10]) {
      | Unit => {}
      | CollectionFull => {}
      }
   }
   Floor::stdout<65>(written)
}
