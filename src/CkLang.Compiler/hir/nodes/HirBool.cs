using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`true` or `false`, written in a program or in Operators.ck.</summary>
public sealed class HirBool(HirSpan span, Token word) : HirExpression(span)
{
    public Token Word { get; } = word;

    public bool Value => Word.Is(Syntax.True);

    protected override IEnumerable<HirNode?> Parts() => [];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitBool(this);
}
