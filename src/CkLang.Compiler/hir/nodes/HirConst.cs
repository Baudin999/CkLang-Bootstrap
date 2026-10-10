using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`const name: Type = value;`</summary>
public sealed class HirConst(HirSpan span, Token name, HirType type, HirExpression value) : HirItem(span)
{
    public Token Name { get; } = name;

    public HirType Type { get; } = type;

    public HirExpression Value { get; } = value;

    protected override IEnumerable<HirNode?> Parts() => [Type, Value];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitConst(this);
}
