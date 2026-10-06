using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`where T is i8 or i16`: the types a Floor leaf's type parameter may take, each but the first after `or`.</summary>
public sealed class WhereClause(
    SourceText file,
    Token keyword,
    Token name,
    Token isWord,
    IReadOnlyList<(Token? Or, TypeRef Type)> types) : Node(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    public Token IsWord { get; } = isWord;

    public IReadOnlyList<(Token? Or, TypeRef Type)> Types { get; } = types;

    public override IEnumerable<object?> Parts() => [Keyword, Name, IsWord, .. Types.SelectMany(type => new object?[] { type.Or, type.Type })];
}
