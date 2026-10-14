using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`true` or `false`, a value of Bool.</summary>
public sealed class BoolExpression(SourceText file, Token word) : Expression(file)
{
    public Token Word { get; } = word;

    public override IEnumerable<object?> Parts() => [Word];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitBool(this);
}
