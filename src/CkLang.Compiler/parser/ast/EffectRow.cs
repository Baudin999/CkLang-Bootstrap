using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`effect File, Clock` after a function's result: exactly the effects its own body uses.</summary>
public sealed class EffectRow(SourceText file, Token keyword, IReadOnlyList<RowEntry> effects) : Node(file)
{
    public Token Keyword { get; } = keyword;

    public IReadOnlyList<RowEntry> Effects { get; } = effects;

    public override IEnumerable<object?> Parts() => [Keyword, .. Effects];
}
