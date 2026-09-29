// Lower — the tree to stack IR, in one forward walk.
//
// The pool is in post-order, so walking it from 0 meets every operand before
// the operator that consumes it: node i becomes op i. No stack and no
// recursion. The data's order pays for the walk's shape.
//
// This is where a name meets the program: a `Let` marks its letter bound, a
// `Name` marks its letter read. Whether every read letter is bound somewhere is
// a question only the whole program answers, so it waits for `Link`.

mod Lower

/// The one place the heap grows, so the one function here that names
/// `effect Heap`. `lower` calls it and names nothing: rows name what a body
/// does directly.
fn emit(ops: List<Mini::Op, ?>, op: Mini::Op) -> Unit effect Heap {
  ops with mut ops ++ [op];
}

/// Append the IR of `nodes[..count]` to `ops`, marking in `names` what it
/// binds and reads. Raises `Twice`.
fn lower(nodes: List<Mini::Node>, count: Int, ops: List<Mini::Op, ?>, names: Link::Names) -> Unit {
  let mut i: Int = 0;
  while<nodes.size> i < count {
    let n = nodes[i];
    match n.shape {
      Mini::Shape::Lit  -> emit(ops, Mini::Op::Push(n.value)),
      Mini::Shape::Name -> {
        names.read[n.value] with mut true;
        emit(ops, Mini::Op::Load(n.value));
      },
      Mini::Shape::Add  -> emit(ops, Mini::Op::Add),
      Mini::Shape::Mul  -> emit(ops, Mini::Op::Mul),
      Mini::Shape::Let  -> {
        bind(names, n.value);
        emit(ops, Mini::Op::Store(n.value));
      },
    }
    i with mut i + 1;
  }
}

fn bind(names: Link::Names, letter: Int) -> Unit effect Panic {
  if names.bound[letter] {
    Panic::raise(Mini::Refusal::Twice,
      "a name is bound once in the whole program; this letter already has a `let`, in this file or another");
  }
  names.bound[letter] with mut true;
}
