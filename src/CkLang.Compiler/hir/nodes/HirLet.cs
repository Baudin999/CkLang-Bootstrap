using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`let mut? name: Type = value;`</summary>
public sealed class HirLet : HirStatement
{
    /// <summary>The `mut`, or null.</summary>
    public Token? Mut { get; init; }

    public required Token Name { get; init; }

    public required HirType Type { get; init; }

    public required HirExpression Value { get; init; }

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitLet(this);
}
