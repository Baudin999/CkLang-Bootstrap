using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`const name: Type = value;`</summary>
public sealed class ConstDecl(
    SourceText file,
    Token keyword,
    Token name,
    Token colon,
    TypeRef type,
    Token equalsSign,
    Expression value,
    Token semicolon) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    public Token Colon { get; } = colon;

    public TypeRef Type { get; } = type;

    public Token EqualsSign { get; } = equalsSign;

    public Expression Value { get; } = value;

    public Token Semicolon { get; } = semicolon;

    public override void Accept(IItemVisitor visitor) => visitor.VisitConst(this);

    public override IEnumerable<object?> Parts() => [Keyword, Name, Colon, Type, EqualsSign, Value, Semicolon];
}
