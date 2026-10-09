using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// An application of an operator Operators.ck declares: its glyph, its fixity and its operands in source order. Every
/// pass reads an infix and a prefix application alike, through the one trait the declaration names, or as the `if` its
/// body is written out as.
/// </summary>
public abstract class OperatorExpression(SourceText file, Token op, Choice? written) : Expression(file)
{
    public Token Operator { get; } = op;

    /// <summary>
    /// The `if` this application stands for when its declaration's body is written out as one, with the operands in
    /// place of the parameters, as <see cref="OperatorDecl.Apply"/> builds it; null for an operator with a trait.
    /// </summary>
    public Choice? Written { get; } = written;

    /// <summary>The <see cref="Written"/> `if` of <paramref name="expression"/> when it is such an application, else null.</summary>
    public static Choice? WrittenOf(Expression expression) => (expression as OperatorExpression)?.Written;

    /// <summary>Whether the operator stands between two operands, rather than before one.</summary>
    public abstract bool Infix { get; }

    public abstract IReadOnlyList<Expression> Operands { get; }

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitOperator(this);
}
