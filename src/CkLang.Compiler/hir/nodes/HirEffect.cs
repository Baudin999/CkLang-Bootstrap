using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`effect Quad { fn four() -&gt; List&lt;byte, 4&gt; }`.</summary>
public sealed class HirEffect : HirItem
{
    public required Token Keyword { get; init; }

    public required Token Name { get; init; }

    public required IReadOnlyList<HirFn> Operations { get; init; }

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitEffect(this);
}
