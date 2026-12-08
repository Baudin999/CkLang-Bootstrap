using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `target.name`, a read of one record field, or the method a call names on a value, with the type arguments it writes
/// after the name, as `cut&lt;3&gt;` of `s.cut&lt;3&gt;()`.
/// </summary>
public sealed class FieldExpression(SourceText file, Expression target, Token dot, Token name, TypeArguments? arguments = null) : Expression(file)
{
    public Expression Target { get; } = target;

    public Token Dot { get; } = dot;

    public Token Name { get; } = name;

    /// <summary>The type arguments a method's call writes after its name, or null when it writes none.</summary>
    public TypeArguments? Arguments { get; } = arguments;

    public override IEnumerable<object?> Parts() => [Target, Dot, Name, Arguments];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitField(this);
}
