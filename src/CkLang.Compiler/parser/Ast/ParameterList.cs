using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `(a: A, b: B)` after a function's name, `&lt;T, size: Size&gt;` after a generic declaration's, or `{ name: T, … }`,
/// a record's fields.
/// </summary>
public sealed class ParameterList(SourceText file, Token open, IReadOnlyList<Parameter> parameters, Token close)
    : Node(file)
{
    public Token Open { get; } = open;

    public IReadOnlyList<Parameter> Parameters { get; } = parameters;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Open, .. Parameters, Close];
}
