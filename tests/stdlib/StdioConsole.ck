// StdioConsole.ck — the provider of `Console` every program has: `line` writes the text's bytes and a line break, 10,
// to stdout through the Floor leaf `stdout`, in one write. A test's run calls its mock instead, which keeps each line
// in `lines`, so a test reads what the code under test wrote as `StdioConsole::mock.lines`. A line past the 16 the mock
// keeps raises, as an append to a full list does.

mod StdioConsole provides Console

mock {
   let mut lines: List<String, 16> = [];

   fn line(text: String) -> Unit {
      mut lines with lines ++ [text];
   }
}

// The line written is the text, a `String`, whose 64 bytes Types.ck sets, and the line break: 65 bytes, so the
// longest text fits. A size names no constant of a stdlib unit yet, so 65 is written out, and it follows `String`.
fn line(text: String) -> Unit {
   let mut written: String<65> = [];
   for b in text {
      mut written with written ++ [b];
   }
   mut written with written ++ [10];
   Floor::stdout<65>(written)
}
