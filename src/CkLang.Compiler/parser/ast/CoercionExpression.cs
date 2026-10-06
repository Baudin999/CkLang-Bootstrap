using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`value::&lt;T&gt;`, a coercion, as in `(n)::&lt;i8&gt;`. `::&lt;` always opens one.</summary>
public sealed class CoercionExpression(SourceText file, Expression value, Token separator, Token open, TypeRef target, Token close)
    : Expression(file)
{
    public Expression Value { get; } = value;

    public Token Separator { get; } = separator;

    public Token Open { get; } = open;

    public TypeRef Target { get; } = target;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Value, Separator, Open, Target, Close];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitCoercion(this);
}
