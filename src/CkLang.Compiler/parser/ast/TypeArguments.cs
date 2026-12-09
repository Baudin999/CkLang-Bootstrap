using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`&lt;A, B&gt;` after a type name, as in `List&lt;Person, size: 12&gt;` or `String&lt;size: 14&gt;`.</summary>
public sealed class TypeArguments(SourceText file, Token open, IReadOnlyList<TypeArgument> arguments, Token close)
    : Node(file)
{
    public Token Open { get; } = open;

    public IReadOnlyList<TypeArgument> Arguments { get; } = arguments;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Open, .. Arguments, Close];
}
