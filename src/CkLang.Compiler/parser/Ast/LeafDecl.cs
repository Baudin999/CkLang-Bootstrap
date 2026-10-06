using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`newtype i8 { size: 8, signed: true, float: false }`: a machine leaf of Floor.ckh and its attributes.</summary>
public sealed class LeafDecl(
    SourceText file,
    Token keyword,
    Token name,
    Token open,
    IReadOnlyList<NamedValue> attributes,
    Token close) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    public Token Open { get; } = open;

    public IReadOnlyList<NamedValue> Attributes { get; } = attributes;

    public Token Close { get; } = close;

    /// <summary>The value of the attribute named <paramref name="name"/>, or null when the leaf does not declare it.</summary>
    public Token? Attribute(string name) => Attributes.FirstOrDefault(attribute => attribute.Name.Text == name)?.Value;

    public override IEnumerable<object?> Parts() => [Keyword, Name, Open, .. Attributes, Close];
}
