using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`let mut? name: Type = value;`</summary>
public sealed class HirLet(HirSpan span, Token? mut, Token name, HirType type, HirExpression value) : HirStatement(span)
{
    /// <summary>The `mut`, or null.</summary>
    public Token? Mut { get; } = mut;

    public Token Name { get; } = name;

    public HirType Type { get; } = type;

    public HirExpression Value { get; } = value;

    protected override IEnumerable<HirNode?> Parts() => [Type, Value];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitLet(this);
}
