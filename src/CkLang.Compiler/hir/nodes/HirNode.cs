namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// The shared body of every HIR node: the one small language the checker reads, built from the AST by
/// <see cref="Hir.HirBuilder"/> with every piece of syntactic sugar removed. A node takes what the source wrote through
/// its constructor and is immutable once built. Its span covers the span of every node it holds.
/// </summary>
public abstract class HirNode(HirSpan span)
{
    public virtual HirSpan Span { get; } = span;
}
