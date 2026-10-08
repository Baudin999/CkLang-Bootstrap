using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`T is i8 or i16` in a `where`: the types one type parameter may take, each but the first after `or`.</summary>
public sealed class Guard(
    SourceText file,
    Token name,
    Token isWord,
    IReadOnlyList<(Token? Or, TypeRef Type)> types,
    Token? comma) : Node(file), ISeparated
{
    public Token Name { get; } = name;

    public Token IsWord { get; } = isWord;

    public IReadOnlyList<(Token? Or, TypeRef Type)> Types { get; } = types;

    public Token? Comma { get; } = comma;

    public override IEnumerable<object?> Parts() => [Name, IsWord, .. Types.SelectMany(type => new object?[] { type.Or, type.Type }), Comma];
}
