using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`let mut? name: Type = value;`</summary>
public sealed class LetStatement(
    SourceText file,
    Token let,
    Token? mut,
    Token name,
    Token colon,
    TypeRef type,
    Token equalsSign,
    Expression value,
    Token semicolon) : Statement(file)
{
    public Token Let { get; } = let;

    public Token? Mut { get; } = mut;

    public Token Name { get; } = name;

    public Token Colon { get; } = colon;

    public TypeRef Type { get; } = type;

    public Token EqualsSign { get; } = equalsSign;

    public Expression Value { get; } = value;

    public Token Semicolon { get; } = semicolon;

    public override IEnumerable<object?> Parts() => [Let, Mut, Name, Colon, Type, EqualsSign, Value, Semicolon];

    public override void Accept(IStatementVisitor visitor) => visitor.VisitLet(this);
}
