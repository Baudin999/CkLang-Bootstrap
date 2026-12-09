using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `derive(Add, Sub, Ord)` after a newtype's representation, each trait of it the newtype inherits, or `derive(*)`, one
/// token, every one. The traits are null for `derive(*)`.
/// </summary>
public sealed class DeriveClause(SourceText file, Token keyword, Token? open, IReadOnlyList<DerivedTrait>? traits, Token? close) : Node(file)
{
    /// <summary>`derive`, or `derive(*)` whole.</summary>
    public Token Keyword { get; } = keyword;

    public Token? Open { get; } = open;

    /// <summary>Each trait it names, with the comma after it; null for `derive(*)`.</summary>
    public IReadOnlyList<DerivedTrait>? Traits { get; } = traits;

    public Token? Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Keyword, Open, .. Traits ?? [], Close];
}
