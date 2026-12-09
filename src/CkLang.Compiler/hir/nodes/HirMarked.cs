using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A marked literal, `12%`, `$12.99` or `EUR23.44`, negative after its sign: its body, the digits, a fraction among
/// them or not, and its markers, a prefix glued before the body, a suffix glued after it, or both. It is of the type
/// whose claim owns its markers wherever it stands, and goes through that claim's door.
/// </summary>
public sealed class HirMarked(HirSpan span, Token? sign, Token? prefix, Token body, Token? suffix) : HirDoorLiteral(span, sign, body)
{
    /// <summary>The marker glued before its body, `$` of `$12.99`, or null.</summary>
    public Token? Prefix { get; } = prefix;

    /// <summary>The marker glued after its body, `%` of `12%`, or null.</summary>
    public Token? Suffix { get; } = suffix;

    /// <summary>Whether its body writes a fraction, as `12.99` of `$12.99` does.</summary>
    public bool Fractional => Literal.Kind == TokenKind.Fraction;

    /// <summary>
    /// <paramref name="name"/> read as a marked literal, `EUR23` as the prefix `EUR` glued to the body `23`, or null
    /// where it is no word glued to an integer body. The resolver reads it where the scope binds the name nothing, once
    /// the builder's phase, <paramref name="built"/>, is sealed: the builder wrote none of its slots, and each holds the
    /// value a slot the builder leaves unwritten holds.
    /// </summary>
    public static HirMarked? Of(HirName name, HirPhase built)
    {
        if (MarkedLiterals.Read(name.Name) is not { } reading)
        {
            return null;
        }

        var literal = new HirMarked(name.Span, null, reading.Prefix, reading.Body, null);
        literal.Seal(built);
        return literal;
    }

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitMarked(this);
}
