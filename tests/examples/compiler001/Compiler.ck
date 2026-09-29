// Compiler — the one actor with a heap, and the one place to read first.
//
// WHAT IS ON THE HEAP, AND WHY ONLY THAT. One file's work is bounded: a source
// is at most `Mini::MOST_BYTES`, its tokens and nodes are sized from it, and
// they live in `compile`'s frame and die with it. What is not bounded is how
// many files the user's directory holds, and the IR of every one of them must
// wait until the program links, because a program that does not link writes
// nothing. So `sections` and `ops` are `?`, and nothing else is.
//
// WHY MESSAGES AND NOT A LOOP. A handler's work must be bounded, and a
// directory is not. So the walk is one `Next` per entry, carrying the kernel's
// offset of the entry after it, and the output is one `Emit` per section. No
// loop anywhere runs over a heap plex.
//
// `effect Heap` appears on `compile`, which grows `sections`, and on
// `Lower::emit`, which grows `ops`. Nowhere else.

mod Compiler

actor heap<64MiB> Compiler "every file's IR waits here until the program links, and how many files there are is the user's directory, not the build's" {
  let mut sections: List<Mini::Section, ?> = [];
  let mut ops:      List<Mini::Op, ?>      = [];
  let mut names:    Link::Names           = zeroed;

  fn spawn() -> Unit {}

  fn receive<Next>(m: Next) -> Unit effect Sources {
    let entry = Sources::entry(Mini::DIR, m.from);
    match entry {
      Sources::Entry::Source(name, next) -> {
        compile(name);
        self.send(Compiler::Next { from: next });
      },
      Sources::Entry::Skip(next) -> self.send(Compiler::Next { from: next }),
      Sources::Entry::End -> {
        Link::check(names);
        self.send(Compiler::Emit { at: 0 });
      },
    }
  }

  fn receive<Emit>(m: Emit) -> Unit effect Terminal {
    if m.at == (sections.len())::Int {
      stop();
    } else {
      let s = sections[m.at];
      Terminal::write(s.name);
      Terminal::end_line();
      let mut i: Int = s.first;
      while<Mini::MOST_BYTES> i < (s.first + s.count) {   // at most one op per source byte
        Ir::print(ops[i]);
        i with mut i + 1;
      }
      self.send(Compiler::Emit { at: m.at + 1 });
    }
  }

  /// One file, from bytes to IR. Every plex but the heap's is a local here.
  fn compile(name: String<64>) -> Unit effect Sources, Heap {
    let source = Sources::load(Mini::DIR, name, Mini::MOST_BYTES);
    let tokens: List<Mini::Token, source.size + 1> = zeroed;    // a token needs a byte; `End` needs none
    let nodes:  List<Mini::Node, tokens.size - 1>  = zeroed;    // a node needs a token that is not `End`

    Lex::lex(source, tokens);
    let count = Parse::parse(tokens, nodes);
    let first: Int = (ops.len())::Int;
    Lower::lower(nodes, count, ops, names);
    sections with mut sections ++ [Mini::Section { name: name, first: first, count: (ops.len())::Int - first }];
  }
}
