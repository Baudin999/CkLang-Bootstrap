// The manifest. No `init`: this compiler is shipped, and the files it compiles
// are the user's, chosen after the build. What it admits is written in
// Mini.ck; what it cannot bound is written on `Compiler`'s heap.

mod Project

const name: String = "compiler001";
const deps: List<String> = [];
