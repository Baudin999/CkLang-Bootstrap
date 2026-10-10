using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`effect Quad { fn four() -&gt; List&lt;byte, 4&gt; }`.</summary>
public sealed class HirEffect(HirSpan span, Token name, IReadOnlyList<HirFn> operations) : HirItem(span)
{
    public Token Name { get; } = name;

    public IReadOnlyList<HirFn> Operations { get; } = operations;

    protected override IEnumerable<HirNode?> Parts() => [.. Operations];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitEffect(this);
}
