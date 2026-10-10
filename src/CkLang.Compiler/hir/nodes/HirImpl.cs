using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`impl&lt;T&gt; Add&lt;…&gt; where … { fn add(…) … }`.</summary>
public sealed class HirImpl : HirItem
{
    public required Token Keyword { get; init; }

    public HirParameterList? Generics { get; init; }

    public required HirType Trait { get; init; }

    public HirWhere? Where { get; init; }

    public required IReadOnlyList<HirFn> Methods { get; init; }

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitImpl(this);
}
