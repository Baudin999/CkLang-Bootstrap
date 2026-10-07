using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`(Int, Int) -&gt; Bool` after `Fn`: the type of each parameter of a lambda, and the type it answers.</summary>
public sealed class FnTypeSignature(
    SourceText file,
    Token open,
    IReadOnlyList<TypeArgument> parameters,
    Token close,
    Token arrow,
    TypeRef result) : Node(file)
{
    public Token Open { get; } = open;

    public IReadOnlyList<TypeArgument> Parameters { get; } = parameters;

    public Token Close { get; } = close;

    public Token Arrow { get; } = arrow;

    public TypeRef Result { get; } = result;

    public override IEnumerable<object?> Parts() => [Open, .. Parameters, Close, Arrow, Result];
}
