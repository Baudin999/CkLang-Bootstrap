using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`record Name { field: Type, … }`. The source order of the fields is their layout order.</summary>
public sealed class RecordDecl(
    SourceText file,
    Token keyword,
    Token name,
    Token open,
    IReadOnlyList<FieldDecl> fields,
    Token close) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    public Token Open { get; } = open;

    public IReadOnlyList<FieldDecl> Fields { get; } = fields;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Keyword, Name, Open, .. Fields, Close];
}
