using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// A type by its name: `Int`, or `List&lt;Person, size: 12&gt;` with its arguments, or `Fn(Int) -&gt; Bool`, the type
/// of a lambda, with its <see cref="Function"/> signature. A type of another module is named through it, `Todo::Task` or
/// `Game::Net::Socket::Conn`: <see cref="Through"/> holds each name before the type's own with the `::` after it, and
/// none when the name stands alone.
/// </summary>
public sealed class NamedTypeRef(SourceText file, Token name, TypeArguments? arguments, FnTypeSignature? function = null,
    IReadOnlyList<(Token Name, Token Separator)>? through = null) : TypeRef(file)
{
    public IReadOnlyList<(Token Name, Token Separator)> Through { get; } = through ?? [];

    public Token Name { get; } = name;

    public TypeArguments? Arguments { get; } = arguments;

    public FnTypeSignature? Function { get; } = function;

    public override IEnumerable<object?> Parts() => [.. Through.SelectMany(step => new[] { step.Name, step.Separator }), Name, Arguments, Function];
}
