using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A name used as a value, or as a callee. No pass has resolved it yet.</summary>
public sealed class HirName : HirExpression
{
    public required Token Name { get; init; }

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitName(this);
}
