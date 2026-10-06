using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>A name used as a value.</summary>
public sealed class NameExpression(SourceText file, Token name) : Expression(file)
{
    public Token Name { get; } = name;

    public override IEnumerable<object?> Parts() => [Name];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitName(this);
}
