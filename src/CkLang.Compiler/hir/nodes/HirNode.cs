namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// The shared body of every HIR node: the one small language the checker reads, built from the AST by
/// <see cref="Hir.HirBuilder"/> with every piece of syntactic sugar removed. A node is immutable once built.
/// </summary>
public abstract class HirNode
{
    public required HirSpan Span { get; init; }
}
