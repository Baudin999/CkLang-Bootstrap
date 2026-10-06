using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// A declaration's body that calls one function on plain names: `Floor::iadd::&lt;i64&gt;(a, b)`, a Floor leaf at its
/// type arguments, or `trait.add(a, b)`, the method of an operator's trait witness.
/// </summary>
public sealed class CallBody(
    SourceText file,
    Token receiver,
    Token separator,
    Token method,
    Token? turbofish,
    TypeArguments? typeArguments,
    Token open,
    IReadOnlyList<(Token Name, Token? Comma)> arguments,
    Token close) : Node(file)
{
    public Token Receiver { get; } = receiver;

    public Token Separator { get; } = separator;

    public Token Method { get; } = method;

    public Token? Turbofish { get; } = turbofish;

    public TypeArguments? TypeArguments { get; } = typeArguments;

    public Token Open { get; } = open;

    public IReadOnlyList<(Token Name, Token? Comma)> Arguments { get; } = arguments;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() =>
        [Receiver, Separator, Method, Turbofish, TypeArguments, Open, .. Arguments.SelectMany(argument => new object?[] { argument.Name, argument.Comma }), Close];
}
