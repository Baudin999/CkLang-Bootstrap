using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// A type by its name: `Int`, or `List&lt;Person, 12&gt;` with its arguments, or `Fn(Int) -&gt; Bool`, the type of a
/// lambda, with its <see cref="Function"/> signature.
/// </summary>
public sealed class NamedTypeRef(SourceText file, Token name, TypeArguments? arguments, FnTypeSignature? function = null) : TypeRef(file)
{
    public Token Name { get; } = name;

    public TypeArguments? Arguments { get; } = arguments;

    public FnTypeSignature? Function { get; } = function;

    public override IEnumerable<object?> Parts() => [Name, Arguments, Function];
}
