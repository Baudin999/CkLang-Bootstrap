mod Main

record Node { kind: Int, left: Int, right: Int }

actor heap<100MiB> Main "the number of files and of AST nodes is decided by the input" {
   let mut nodes: List<Node, ?> = [];

   fn spawn() -> Unit {}
}
