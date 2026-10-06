using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`target.name`, a read of one record field.</summary>
public sealed class FieldExpression(SourceText file, Expression target, Token dot, Token name) : Expression(file)
{
    public Expression Target { get; } = target;

    public Token Dot { get; } = dot;

    public Token Name { get; } = name;

    public override IEnumerable<object?> Parts() => [Target, Dot, Name];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitField(this);
}
