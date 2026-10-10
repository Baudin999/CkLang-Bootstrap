using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`type Int = i64`.</summary>
public sealed class HirAlias : HirItem
{
    public required Token Keyword { get; init; }

    public required Token Name { get; init; }

    public required HirType Target { get; init; }

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitAlias(this);
}
