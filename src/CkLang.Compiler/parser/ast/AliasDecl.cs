using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `type Int = i64` or `type String&lt;size: Size&gt; = List&lt;byte, size: size&gt;`: a transparent alias, the same
/// type under another name, at the value parameters it declares.
/// </summary>
public sealed class AliasDecl(SourceText file, Token keyword, Token name, ParameterList? generics, Token equalsSign, TypeRef target) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    /// <summary>The parameters it declares, or null when none are written.</summary>
    public ParameterList? Generics { get; } = generics;

    public Token EqualsSign { get; } = equalsSign;

    public TypeRef Target { get; } = target;

    public override void Accept(IItemVisitor visitor) => visitor.VisitAlias(this);

    public override IEnumerable<object?> Parts() => [Keyword, Name, Generics, EqualsSign, Target];
}
