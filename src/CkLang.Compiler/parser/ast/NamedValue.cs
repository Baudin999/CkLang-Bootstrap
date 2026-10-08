using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `name: value` inside an <see cref="AttributeBlock"/>, as in `size: 8` or `signed: true`, and the comma after it
/// when one follows. The value is an expression, except after the keyword `trait`, which names a type:
/// `trait: Add&lt;A, B, R&gt;`.
/// </summary>
public sealed class NamedValue(SourceText file, Token name, Token colon, Expression? value, TypeRef? type, Token? comma)
    : Node(file), ISeparated
{
    public Token Name { get; } = name;

    public Token Colon { get; } = colon;

    public Expression? Value { get; } = value;

    public TypeRef? Type { get; } = type;

    public Token? Comma { get; } = comma;

    /// <summary>The value's one token when it is a lone integer, Bool or name, such as `8` or `true`; else null.</summary>
    public Token? Word => Value is IntegerExpression or BoolExpression or NameExpression ? Value.Tokens().Single() : null;

    public override IEnumerable<object?> Parts() => [Name, Colon, Value, Type, Comma];
}
