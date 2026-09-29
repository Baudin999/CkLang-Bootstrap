// Parse — tokens to a tree, stored in post-order.
//
// Two precedence levels are two loops: `sum` loops over `product`, `product`
// loops over `atom`. Neither calls itself, so there is no frame chain to bound
// and no `rec<N>`. Each operator is written after both of its operands, which
// is what makes the pool post-order and lets `Lower` walk it forward.
//
// `into` is sized from `toks`: every token but `End` makes at most one node.

mod Parse

/// Where the parse stands: the next token to read and the next node to write.
record Cursor {
  at:    Int,
  count: Int,
}

/// `file`: `let` bindings until `End`. Answers how many nodes it wrote.
fn parse(toks: List<Mini::Token>, into: List<Mini::Node, toks.size - 1>) -> Int {
  let mut c = Cursor { at: 0, count: 0 };

  while<toks.size> toks[c.at].kind == Mini::Kind::Let {
    let name = binding_name(toks, c.at);
    let value = sum(toks, into, c with { at: c.at + 3 });
    c with mut place(into, value, Mini::Node { shape: Mini::Shape::Let, value: name });
  }
  finish(toks, c.at);
  c.count
}

/// `let x =`: answers the letter, or refuses.
fn binding_name(toks: List<Mini::Token>, at: Int) -> Int effect Panic {
  if toks[at + 1].kind != Mini::Kind::Name {
    Panic::raise(Mini::Refusal::Expected,
      "`let` names what it binds, and a name is one lowercase letter");
  }
  if toks[at + 2].kind != Mini::Kind::Equals {
    Panic::raise(Mini::Refusal::Expected,
      "a binding is `let x = …`; the `=` is missing");
  }
  toks[at + 1].value
}

fn finish(toks: List<Mini::Token>, at: Int) -> Unit effect Panic {
  if toks[at].kind != Mini::Kind::End {
    Panic::raise(Mini::Refusal::Expected,
      "a Mini file is `let` bindings and nothing else; this token starts none");
  }
}

/// `sum := product ('+' product)*`
fn sum(toks: List<Mini::Token>, into: List<Mini::Node>, from: Cursor) -> Cursor {
  let mut c = product(toks, into, from);
  while<toks.size> toks[c.at].kind == Mini::Kind::Plus {
    let right = product(toks, into, c with { at: c.at + 1 });
    c with mut place(into, right, Mini::Node { shape: Mini::Shape::Add, value: 0 });
  }
  c
}

/// `prod := atom ('*' atom)*`
fn product(toks: List<Mini::Token>, into: List<Mini::Node>, from: Cursor) -> Cursor {
  let mut c = atom(toks, into, from);
  while<toks.size> toks[c.at].kind == Mini::Kind::Star {
    let right = atom(toks, into, c with { at: c.at + 1 });
    c with mut place(into, right, Mini::Node { shape: Mini::Shape::Mul, value: 0 });
  }
  c
}

/// `atom := number | name`
fn atom(toks: List<Mini::Token>, into: List<Mini::Node>, c: Cursor) -> Cursor effect Panic {
  let t = toks[c.at];
  let next = c with { at: c.at + 1 };
  match t.kind {
    Mini::Kind::Number -> place(into, next, Mini::Node { shape: Mini::Shape::Lit,  value: t.value }),
    Mini::Kind::Name   -> place(into, next, Mini::Node { shape: Mini::Shape::Name, value: t.value }),
    _ -> Panic::raise(Mini::Refusal::Expected,
      "a number or a one-letter name goes here"),
  }
}

/// The one write into the pool.
fn place(into: List<Mini::Node>, c: Cursor, n: Mini::Node) -> Cursor {
  into[c.count] with mut n;
  c with { count: c.count + 1 }
}
