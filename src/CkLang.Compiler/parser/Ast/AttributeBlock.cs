using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`{ name: value, … }`, the attributes of a machine leaf or an operator; a comma may end the list.</summary>
public sealed class AttributeBlock(SourceText file, Token open, IReadOnlyList<NamedValue> attributes, Token close)
    : Node(file)
{
    public Token Open { get; } = open;

    public IReadOnlyList<NamedValue> Attributes { get; } = attributes;

    public Token Close { get; } = close;

    /// <summary>The attribute named <paramref name="name"/>, or null when the block does not declare it.</summary>
    public NamedValue? Find(string name) => Attributes.FirstOrDefault(attribute => attribute.Name.Text == name);

    public override IEnumerable<object?> Parts() => [Open, .. Attributes, Close];
}
