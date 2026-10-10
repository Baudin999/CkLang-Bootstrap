using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`trait Add&lt;A, B, R&gt; { fn add(a: A, b: B) -&gt; R }`.</summary>
public sealed class HirTrait : HirItem
{
    public required Token Keyword { get; init; }

    public required Token Name { get; init; }

    public HirParameterList? Generics { get; init; }

    public HirComposes? Composes { get; init; }

    public required IReadOnlyList<HirFn> Methods { get; init; }

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitTrait(this);
}
