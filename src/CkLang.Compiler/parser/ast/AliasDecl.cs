using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`type Int = i64`: a transparent alias, the same type under another name.</summary>
public sealed class AliasDecl(SourceText file, Token keyword, Token name, Token equalsSign, TypeRef target) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    public Token EqualsSign { get; } = equalsSign;

    public TypeRef Target { get; } = target;

    public override void Accept(IItemVisitor visitor) => visitor.VisitAlias(this);

    public override IEnumerable<object?> Parts() => [Keyword, Name, EqualsSign, Target];
}
