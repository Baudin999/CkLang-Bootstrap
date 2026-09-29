// Compiler — the one actor with a heap, and the one place to read first.
//
// WHAT IS ON THE HEAP, AND WHY ONLY THAT. One file's work is bounded: a
// source is at most `compiler::Mini::MOST_BYTES`, its tokens and nodes are
// sized from it, and they live in `compile`'s frame and die with it. What is
// not bounded is how many files the user's directory holds, and the IR of
// every one of them must wait until the program links, because a program that
// does not link writes nothing. So `sections` and `ops` are `?`, and nothing else is.
//
// WHY MESSAGES AND NOT A LOOP. A handler's work must be bounded, and a
// directory is not. So the walk is one `Next` per entry, carrying the kernel's
// offset of the entry after it, and the output is one `Emit` per section. No
// loop anywhere runs over a heap plex.
//
// `effect Heap` appears on `compile`, which grows `sections`, and on
// `compiler::Lower::emit`, which grows `ops`. Nowhere else.

mod Compiler

actor heap<64MiB> Compiler "every file's IR waits here until the program links, and how many files there are is the user's directory, not the build's" {
  let mut sections: List<compiler::Mini::Section, ?> = [];
  let mut ops:      List<compiler::Mini::Op, ?>      = [];
  let mut names:    compiler::Link::Names           = compiler::Link::Names { bound: [], read: [] };

  fn spawn() -> Unit {}

  fn receive<Next>(m: Next) -> Unit effect compiler::Sources {
    let entry = compiler::Sources::entry(compiler::Mini::DIR, m.from);
    match entry {
      compiler::Sources::Entry::Source(name, next) -> {
        compile(name);
        self.send(compiler::Compiler::Next { from: next });
      },
      compiler::Sources::Entry::Skip(next) -> self.send(compiler::Compiler::Next { from: next }),
      compiler::Sources::Entry::End -> {
        compiler::Link::check(names);
        self.send(compiler::Compiler::Emit { at: 0 });
      },
    }
  }

  fn receive<Emit>(m: Emit) -> Unit effect console::Terminal {
    if m.at == (sections.len())::Int {
      stop();
    } else {
      let s = sections[m.at];
      console::Terminal::write(s.name);
      console::Terminal::end_line();
      let mut i: Int = s.first;
      while<compiler::Mini::MOST_BYTES> i < (s.first + s.count) {   // at most one op per source byte
        compiler::Ir::print(ops[i]);
        i with mut i + 1;
      }
      self.send(compiler::Compiler::Emit { at: m.at + 1 });
    }
  }

  /// One file, from bytes to IR. Every plex but the heap's is a local here.
  fn compile(name: String<64>) -> Unit effect compiler::Sources, Heap {
    let source = compiler::Sources::load(compiler::Mini::DIR, name, compiler::Mini::MOST_BYTES);
    let tokens: List<compiler::Mini::Token, source.size + 1> = [];        // a token needs a byte; `End` needs none
    let nodes:  List<compiler::Mini::Node, tokens.size - 1>  = [];        // a node needs a token that is not `End`

    compiler::Lex::lex(source, tokens);
    let count = compiler::Parse::parse(tokens, nodes);
    let first: Int = (ops.len())::Int;
    compiler::Lower::lower(nodes, count, ops, names);
    sections with mut sections ++ [compiler::Mini::Section { name: name, first: first, count: (ops.len())::Int - first }];
  }
}
