using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `data Shape { | Circle { r: Int } | Square { side: Int } }`: a union over records, each variant a record that a `|`
/// opens. The source order of the variants is the order of their tags. A generic one, `data Option&lt;T&gt; { | Some&lt;T&gt; | None }`,
/// declares its type parameters after its name.
/// </summary>
public sealed class DataDecl(
    SourceText file,
    Token keyword,
    Token name,
    ParameterList? generics,
    Token open,
    IReadOnlyList<RecordDecl> variants,
    Token close) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    /// <summary>`&lt;T, U&gt;`, the type parameters; null for a data type without any.</summary>
    public ParameterList? Generics { get; } = generics;

    public Token Open { get; } = open;

    public IReadOnlyList<RecordDecl> Variants { get; } = variants;

    public Token Close { get; } = close;

    public override void Accept(IItemVisitor visitor) => visitor.VisitData(this);

    public override IEnumerable<object?> Parts() => [Keyword, Name, Generics, Open, .. Variants, Close];
}
