using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`[]`. This slice parses only the empty list literal, which project.ck uses for `deps`.</summary>
public sealed class ListExpression(SourceText file, Token open, Token close) : Expression(file)
{
    public Token Open { get; } = open;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Open, Close];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitList(this);
}
