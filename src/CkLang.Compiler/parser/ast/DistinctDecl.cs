using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `newtype Meters = Int`: a distinct type with the representation of the type it names, its size, alignment and values,
/// and nothing more. Unlike `type Size = Int`, it is not that type.
/// </summary>
public sealed class DistinctDecl(SourceText file, Token keyword, Token name, Token equalsSign, TypeRef representation) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    public Token EqualsSign { get; } = equalsSign;

    public TypeRef Representation { get; } = representation;

    public override void Accept(IItemVisitor visitor) => visitor.VisitDistinct(this);

    public override IEnumerable<object?> Parts() => [Keyword, Name, EqualsSign, Representation];
}
