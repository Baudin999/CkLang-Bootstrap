using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `data Shape { | Circle { r: Int } | Square { side: Int } }`: a union over records, each variant a record that a `|`
/// opens. The source order of the variants is the order of their tags.
/// </summary>
public sealed class DataDecl(
    SourceText file,
    Token keyword,
    Token name,
    Token open,
    IReadOnlyList<RecordDecl> variants,
    Token close) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    public Token Open { get; } = open;

    public IReadOnlyList<RecordDecl> Variants { get; } = variants;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Keyword, Name, Open, .. Variants, Close];
}
