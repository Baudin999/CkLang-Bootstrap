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
fn emit(ops: List<compiler::Mini::Op, ?>, op: compiler::Mini::Op) -> Unit effect Heap {
  ops with mut ops ++ [op];
}

/// Append the IR of `nodes[..count]` to `ops`, marking in `names` what it
/// binds and reads. Raises `Twice`.
fn lower(nodes: List<compiler::Mini::Node>, count: Int, ops: List<compiler::Mini::Op, ?>, names: compiler::Link::Names) -> Unit {
  let mut i: Int = 0;
  while<nodes.size> i < count {
    let n = nodes[i];
    match n.shape {
      compiler::Mini::Shape::Lit  -> emit(ops, compiler::Mini::Op::Push(n.value)),
      compiler::Mini::Shape::Name -> {
        compiler::Link::note(names.read, n.value);
        emit(ops, compiler::Mini::Op::Load(n.value));
      },
      compiler::Mini::Shape::Add  -> emit(ops, compiler::Mini::Op::Add),
      compiler::Mini::Shape::Mul  -> emit(ops, compiler::Mini::Op::Mul),
      compiler::Mini::Shape::Let  -> {
        bind(names, n.value);
        emit(ops, compiler::Mini::Op::Store(n.value));
      },
    }
    i with mut i + 1;
  }
}

fn bind(names: compiler::Link::Names, letter: Int) -> Unit effect Panic {
  if Searchable::contains(letter, names.bound) {
    Panic::raise(compiler::Mini::Refusal::Twice,
      "a name is bound once in the whole program; this letter already has a `let`, in this file or another");
  }
  compiler::Link::note(names.bound, letter);
}
