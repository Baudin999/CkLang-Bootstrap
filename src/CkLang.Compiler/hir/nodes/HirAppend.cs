using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`xs with mut xs ++ [a, b];`, the one spelling of an append, in core terms: each element of <see cref="Added"/> is appended to <see cref="Target"/> in order. The written list it extends and the `++` are kept for the messages that name them.</summary>
public sealed class HirAppend : HirStatement
{
    public required HirExpression Target { get; init; }

    /// <summary>The left of the `++`, which must be the target.</summary>
    public required HirExpression Extended { get; init; }

    /// <summary>The `++`.</summary>
    public required Token Operator { get; init; }

    public required HirList Added { get; init; }

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitAppend(this);
}
