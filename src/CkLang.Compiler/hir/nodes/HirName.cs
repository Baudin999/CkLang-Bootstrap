using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A name used as a value, or as a callee. No pass has resolved it yet.</summary>
public sealed class HirName(HirSpan span, Token name) : HirExpression(span)
{
    public Token Name { get; } = name;

    protected override IEnumerable<HirNode?> Parts() => [];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitName(this);
}
