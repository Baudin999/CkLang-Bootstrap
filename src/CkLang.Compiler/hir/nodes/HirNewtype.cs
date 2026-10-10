using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`newtype List&lt;T, size: Size&gt; composes Collection&lt;T, size&gt;`.</summary>
public sealed class HirNewtype : HirItem
{
    public required Token Keyword { get; init; }

    public required Token Name { get; init; }

    public HirParameterList? Generics { get; init; }

    public required HirComposes Composes { get; init; }

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitNewtype(this);
}
