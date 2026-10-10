using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`target.name`, a read of one record field.</summary>
public sealed class HirField(HirSpan span, HirExpression target, Token name) : HirExpression(span)
{
    public HirExpression Target { get; } = target;

    public Token Name { get; } = name;

    protected override IEnumerable<HirNode?> Parts() => [Target];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitField(this);
}
