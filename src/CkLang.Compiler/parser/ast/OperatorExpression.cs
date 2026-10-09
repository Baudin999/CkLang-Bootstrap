using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// An application of an operator Operators.ck declares: its glyph, its fixity and its operands in source order. Every
/// pass reads an infix and a prefix application alike, through the one trait the declaration names, or as the `if` its
/// body is written out as.
/// </summary>
public abstract class OperatorExpression(SourceText file, Token op) : Expression(file)
{
    public Token Operator { get; } = op;

    /// <summary>Whether the operator stands between two operands, rather than before one.</summary>
    public abstract bool Infix { get; }

    public abstract IReadOnlyList<Expression> Operands { get; }

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitOperator(this);
}
