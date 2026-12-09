using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `where T is i8 or i16, U is Foo` or `where q >= p and q - p <= 18`: its items, guards and bounds, each but the last
/// followed by a comma.
/// </summary>
public sealed class WhereClause(SourceText file, Token keyword, IReadOnlyList<ISeparated> items) : Node(file)
{
    public Token Keyword { get; } = keyword;

    public IReadOnlyList<ISeparated> Items { get; } = items;

    /// <summary>One guard per type parameter.</summary>
    public IReadOnlyList<Guard> Guards => [.. Items.OfType<Guard>()];

    /// <summary>The bounds on value parameters.</summary>
    public IReadOnlyList<Bound> Bounds => [.. Items.OfType<Bound>()];

    public override IEnumerable<object?> Parts() => [Keyword, .. Items];
}
