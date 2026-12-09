using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// A marked literal, `12%`, `$12.99` or `EUR23.44`, negative after a `-`: its body, the digits, a fraction among them
/// or not, and the markers glued to it, a prefix before it, a suffix after it, or both, which name the claim that reads
/// it.
/// </summary>
public sealed class MarkedExpression(SourceText file, Token? sign, Token? prefix, Token body, Token? suffix) : Expression(file)
{
    public Token? Sign { get; } = sign;

    /// <summary>The marker glued in front of its body, `$` of `$12.99`, or null.</summary>
    public Token? Prefix { get; } = prefix;

    /// <summary>Its digits, `12` of `12%`, an integer or a fractional token.</summary>
    public Token Body { get; } = body;

    /// <summary>The marker glued after its body, `%` of `12%`, or null.</summary>
    public Token? Suffix { get; } = suffix;

    public override IEnumerable<object?> Parts() => [Sign, Prefix, Body, Suffix];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitMarked(this);
}
