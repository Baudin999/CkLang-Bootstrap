// Ir — one op as one line of text, through `Terminal`.

mod Ir

fn letter(slot: Int) -> String = Show::show((slot + 97)::Char)

fn print(op: compiler::Mini::Op) -> Unit effect console::Terminal {
  match op {
    compiler::Mini::Op::Push(n)  -> { console::Terminal::write("  push "::String);  console::Terminal::write(Show::show(n)); },
    compiler::Mini::Op::Load(s)  -> { console::Terminal::write("  load "::String);  console::Terminal::write(letter(s)); },
    compiler::Mini::Op::Store(s) -> { console::Terminal::write("  store "::String); console::Terminal::write(letter(s)); },
    compiler::Mini::Op::Add      -> console::Terminal::write("  add"::String),
    compiler::Mini::Op::Mul      -> console::Terminal::write("  mul"::String),
  }
  console::Terminal::end_line();
}
