using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`fn name() -> Type { ... }`. This slice parses only the empty parameter list.</summary>
public sealed class FnDecl(
    SourceText file,
    Token fn,
    Token name,
    Token openParen,
    Token closeParen,
    Token arrow,
    TypeRef returnType,
    Block body) : Item(file)
{
    public Token Fn { get; } = fn;

    public Token Name { get; } = name;

    public Token OpenParen { get; } = openParen;

    public Token CloseParen { get; } = closeParen;

    public Token Arrow { get; } = arrow;

    public TypeRef ReturnType { get; } = returnType;

    public Block Body { get; } = body;

    public override IEnumerable<object?> Parts() => [Fn, Name, OpenParen, CloseParen, Arrow, ReturnType, Body];
}
