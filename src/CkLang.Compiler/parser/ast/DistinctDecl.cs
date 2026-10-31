using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `newtype Meters = Int` or `newtype Decimal&lt;places: Size&gt; = i64`: a distinct type with the representation of the
/// type it names, its size, alignment and values, and nothing more, and the value parameters it declares, each of which
/// makes another type. Unlike `type Size = Int`, it is not that type.
/// </summary>
public sealed class DistinctDecl(SourceText file, Token keyword, Token name, ParameterList? generics, Token equalsSign, TypeRef representation) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    /// <summary>The parameters it declares, or null when none are written.</summary>
    public ParameterList? Generics { get; } = generics;

    public Token EqualsSign { get; } = equalsSign;

    public TypeRef Representation { get; } = representation;

    public override void Accept(IItemVisitor visitor) => visitor.VisitDistinct(this);

    public override IEnumerable<object?> Parts() => [Keyword, Name, Generics, EqualsSign, Representation];
}
