using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`while&lt;N&gt; condition`: while the condition holds, at most N times.</summary>
public sealed class HirWhile : HirLoopHead
{
    /// <summary>The written bound N.</summary>
    public required Token Bound { get; init; }

    public required HirExpression Condition { get; init; }

    public override T Accept<T>(IHirLoopHeadVisitor<T> visitor) => visitor.VisitWhile(this);
}
