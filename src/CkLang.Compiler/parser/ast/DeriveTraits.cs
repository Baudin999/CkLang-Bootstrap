using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`derive(Add, Sub, Ord)`: each trait of its representation the newtype inherits, one or more.</summary>
public sealed class DeriveTraits(SourceText file, Token keyword, Token open, IReadOnlyList<DerivedTrait> traits, Token close) : DeriveClause(file)
{
    public Token Keyword { get; } = keyword;

    public Token Open { get; } = open;

    /// <summary>Each trait it names, with the comma after it.</summary>
    public IReadOnlyList<DerivedTrait> Traits { get; } = traits;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Keyword, Open, .. Traits, Close];
}
