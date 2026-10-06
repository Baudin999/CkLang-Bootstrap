using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`value::Type`, the written coercion of docs/03-types.md.</summary>
public sealed class CoerceExpression(SourceText file, Expression value, Token separator, TypeRef target)
    : Expression(file)
{
    public Expression Value { get; } = value;

    public Token Separator { get; } = separator;

    public TypeRef Target { get; } = target;

    public override IEnumerable<object?> Parts() => [Value, Separator, Target];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitCoerce(this);
}
