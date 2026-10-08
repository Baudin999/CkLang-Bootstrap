using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `T is i8 or i16` or `T is Area and Sides` in a `where`: the types or traits that guard one type parameter, each but
/// the first after its joiner, `or` or `and`.
/// </summary>
public sealed class Guard(
    SourceText file,
    Token name,
    Token isWord,
    IReadOnlyList<(Token? Joiner, TypeRef Type)> types,
    Token? comma) : Node(file), ISeparated
{
    public Token Name { get; } = name;

    public Token IsWord { get; } = isWord;

    public IReadOnlyList<(Token? Joiner, TypeRef Type)> Types { get; } = types;

    public Token? Comma { get; } = comma;

    public override IEnumerable<object?> Parts() => [Name, IsWord, .. Types.SelectMany(type => new object?[] { type.Joiner, type.Type }), Comma];
}
