// Ir — one op as one line of text, through `Terminal`.

mod Ir

fn letter(slot: Int) -> String = Show::show((slot + 97)::Char)

fn print(op: Mini::Op) -> Unit effect Terminal {
  match op {
    Mini::Op::Push(n)  -> { Terminal::write("  push "::String);  Terminal::write(Show::show(n)); },
    Mini::Op::Load(s)  -> { Terminal::write("  load "::String);  Terminal::write(letter(s)); },
    Mini::Op::Store(s) -> { Terminal::write("  store "::String); Terminal::write(letter(s)); },
    Mini::Op::Add      -> Terminal::write("  add"::String),
    Mini::Op::Mul      -> Terminal::write("  mul"::String),
  }
  Terminal::end_line();
}
