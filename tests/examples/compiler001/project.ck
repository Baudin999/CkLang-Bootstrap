// The manifest. No `init`: this compiler is shipped, and the files it compiles
// are the user's, chosen after the build. What it admits is written in
// compiler/Mini.ckh; what it cannot bound is written on `Compiler`'s heap.
//
// `compiler/` is a folder of this program, so its modules are
// `compiler::Lex`, `compiler::Parse`, … `console/` is a unit of its own, a
// library with its own manifest, and it is the one dependency.

mod Project

const name: String = "compiler001";
const deps: List<String> = ["console"];
