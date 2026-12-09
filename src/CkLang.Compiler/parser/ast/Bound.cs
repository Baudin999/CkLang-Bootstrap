using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `q >= p and q - p <= 18` in a `where`: comparisons of sizes over a function's value parameters, each but the first
/// after its `and`, and the comma after them.
/// </summary>
public sealed class Bound(SourceText file, Comparison first, IReadOnlyList<(Token And, Comparison Comparison)> joined, Token? comma)
    : Node(file), ISeparated
{
    public Comparison First { get; } = first;

    public IReadOnlyList<(Token And, Comparison Comparison)> Joined { get; } = joined;

    public Token? Comma { get; } = comma;

    public override IEnumerable<object?> Parts() => [First, .. Joined.SelectMany(each => new object?[] { each.And, each.Comparison }), Comma];
}
