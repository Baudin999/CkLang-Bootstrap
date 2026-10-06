using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>One element of a list literal or one argument of a call, and the comma after it when one follows.</summary>
public sealed class ListElement(SourceText file, Expression value, Token? comma) : Node(file), ISeparated
{
    public Expression Value { get; } = value;

    public Token? Comma { get; } = comma;

    public override IEnumerable<object?> Parts() => [Value, Comma];
}
