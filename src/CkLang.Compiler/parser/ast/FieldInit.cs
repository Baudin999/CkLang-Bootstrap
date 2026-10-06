using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`name: value` inside a record literal, and the comma after it when one follows.</summary>
public sealed class FieldInit(SourceText file, Token name, Token colon, Expression value, Token? comma) : Node(file), ISeparated
{
    public Token Name { get; } = name;

    public Token Colon { get; } = colon;

    public Expression Value { get; } = value;

    public Token? Comma { get; } = comma;

    public override IEnumerable<object?> Parts() => [Name, Colon, Value, Comma];
}
