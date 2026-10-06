using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `name: value` inside a leaf's or an operator's braces, as in `size: 8`, `signed: true` or `trait: Add&lt;A, B, R&gt;`,
/// and the comma after it when one follows. The value is an integer or a type.
/// </summary>
public sealed class NamedValue(SourceText file, Token name, Token colon, Token? integer, TypeRef? type, Token? comma)
    : Node(file)
{
    public Token Name { get; } = name;

    public Token Colon { get; } = colon;

    public Token? Integer { get; } = integer;

    public TypeRef? Type { get; } = type;

    public Token? Comma { get; } = comma;

    /// <summary>The value's one token: the integer, or the type's name.</summary>
    public Token Value => Integer ?? Type!.Name;

    public override IEnumerable<object?> Parts() => [Name, Colon, Integer, Type, Comma];
}
