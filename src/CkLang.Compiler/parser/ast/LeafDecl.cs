using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`newtype i8 { size: 8, signed: true, float: false }`: a machine leaf of Floor.ckh and its attributes.</summary>
public sealed class LeafDecl(SourceText file, Token keyword, Token name, AttributeBlock attributes) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    public AttributeBlock Attributes { get; } = attributes;

    public override void Accept(IItemVisitor visitor) => visitor.VisitLeaf(this);

    public override IEnumerable<object?> Parts() => [Keyword, Name, Attributes];
}
