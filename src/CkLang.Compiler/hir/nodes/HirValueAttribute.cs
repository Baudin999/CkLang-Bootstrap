using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`precedence: 9`, an attribute of an operator whose value is an expression.</summary>
public sealed class HirValueAttribute(HirSpan span, Token name, HirExpression value) : HirAttribute(span, name)
{
    public HirExpression Value { get; } = value;

    protected override IEnumerable<HirNode?> Parts() => [Value];

    public override T Accept<T>(IHirAttributeVisitor<T> visitor) => visitor.VisitValue(this);
}
