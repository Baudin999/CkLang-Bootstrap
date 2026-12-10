using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `newtype Meters = Int` or `newtype Decimal&lt;places: Size&gt; = i64`: a distinct type with the representation of the
/// type it names, its size, alignment and values, and nothing more, and the value parameters it declares, each of which
/// makes another type. Unlike `type Size = Int`, it is not that type. Its `derive`, when it writes one, names the traits
/// of its representation it inherits. A distinct type of the kernel writes its attributes after its name, as
/// `newtype KernelPath { terminated: true } = String<size: 64>`.
/// </summary>
public sealed class DistinctDecl(SourceText file, Token keyword, Token name, AttributeBlock? attributes, ParameterList? generics, Token equalsSign, TypeRef representation, DeriveClause? derive) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    /// <summary>`{ terminated: true }` after the name, the attributes of a distinct type of the kernel, or null.</summary>
    public AttributeBlock? Attributes { get; } = attributes;

    /// <summary>The parameters it declares, or null when none are written.</summary>
    public ParameterList? Generics { get; } = generics;

    public Token EqualsSign { get; } = equalsSign;

    public TypeRef Representation { get; } = representation;

    /// <summary>The traits it inherits, or null when it writes no `derive` and inherits none.</summary>
    public DeriveClause? Derive { get; } = derive;

    public override void Accept(IItemVisitor visitor) => visitor.VisitDistinct(this);

    public override object?[] Parts() => [Keyword, Name, Attributes, Generics, EqualsSign, Representation, Derive];
}
