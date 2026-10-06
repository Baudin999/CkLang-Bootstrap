using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`[a, b, …]`, a list literal. Its capacity comes from the type it is written into.</summary>
public sealed class ListExpression(SourceText file, Token open, IReadOnlyList<ListElement> elements, Token close)
    : Expression(file)
{
    public Token Open { get; } = open;

    public IReadOnlyList<ListElement> Elements { get; } = elements;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Open, .. Elements, Close];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitList(this);
}
