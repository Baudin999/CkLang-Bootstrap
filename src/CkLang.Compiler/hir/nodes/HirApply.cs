using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>An application of an operator Operators.ck declares with a trait: its glyph, its fixity and its operands in source order.</summary>
public sealed class HirApply : HirExpression
{
    public required Token Operator { get; init; }

    /// <summary>Whether the operator stands between two operands, rather than before one.</summary>
    public required bool Infix { get; init; }

    public required IReadOnlyList<HirExpression> Operands { get; init; }

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitApply(this);
}
