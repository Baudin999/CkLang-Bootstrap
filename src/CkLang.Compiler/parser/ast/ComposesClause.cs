using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`composes Collection&lt;T, size&gt;, Equals`: the traits a newtype or a trait composes.</summary>
public sealed class ComposesClause(SourceText file, Token keyword, IReadOnlyList<TypeArgument> traits) : Node(file)
{
    public Token Keyword { get; } = keyword;

    /// <summary>Each trait as a type, with the comma after it.</summary>
    public IReadOnlyList<TypeArgument> Traits { get; } = traits;

    public override IEnumerable<object?> Parts() => [Keyword, .. Traits];
}
