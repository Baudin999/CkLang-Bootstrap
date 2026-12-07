using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// A type by its name: `Int`, or `List&lt;Person, 12&gt;` with its arguments, or `Fn(Int) -&gt; Bool`, the type of a
/// lambda, with its <see cref="Function"/> signature. A type of another module is named through it, `Todo::Task`:
/// <see cref="Module"/> is the `Todo` and <see cref="Separator"/> the `::`, and both are null when the name stands alone.
/// </summary>
public sealed class NamedTypeRef(SourceText file, Token name, TypeArguments? arguments, FnTypeSignature? function = null,
    Token? module = null, Token? separator = null) : TypeRef(file)
{
    public Token? Module { get; } = module;

    public Token? Separator { get; } = separator;

    public Token Name { get; } = name;

    public TypeArguments? Arguments { get; } = arguments;

    public FnTypeSignature? Function { get; } = function;

    public override IEnumerable<object?> Parts() => [Module, Separator, Name, Arguments, Function];
}
