namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A statement inside a block.</summary>
public abstract class HirStatement(HirSpan span) : HirNode(span)
{
    public abstract T Accept<T>(IHirStatementVisitor<T> visitor);
}
