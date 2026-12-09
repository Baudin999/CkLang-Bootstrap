using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// A marked literal, `12%` or `5km`, negative after a `-`: its body, the digits, and the marker glued after them, which
/// names the claim that reads it.
/// </summary>
public sealed class MarkedExpression(SourceText file, Token? sign, Token body, Token marker) : Expression(file)
{
    public Token? Sign { get; } = sign;

    /// <summary>Its digits, `12` of `12%`.</summary>
    public Token Body { get; } = body;

    /// <summary>The marker glued after its digits, `%` of `12%`.</summary>
    public Token Marker { get; } = marker;

    public override IEnumerable<object?> Parts() => [Sign, Body, Marker];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitMarked(this);
}
