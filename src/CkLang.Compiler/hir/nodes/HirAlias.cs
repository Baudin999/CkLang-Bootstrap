using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`type Int = i64`.</summary>
public sealed class HirAlias(HirSpan span, Token name, HirType target) : HirItem(span)
{
    public Token Name { get; } = name;

    public HirType Target { get; } = target;

    protected override IEnumerable<HirNode?> Parts() => [Target];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitAlias(this);
}
