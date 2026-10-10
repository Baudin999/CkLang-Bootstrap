using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`while&lt;N&gt; condition`: while the condition holds, at most N times.</summary>
public sealed class HirWhile(HirSpan span, Token bound, HirExpression condition) : HirLoopHead(span)
{
    /// <summary>The written bound N.</summary>
    public Token Bound { get; } = bound;

    public HirExpression Condition { get; } = condition;

    protected override IEnumerable<HirNode?> Parts() => [Condition];

    public override T Accept<T>(IHirLoopHeadVisitor<T> visitor) => visitor.VisitWhile(this);
}
