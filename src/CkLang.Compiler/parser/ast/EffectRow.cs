using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`effect File, Clock` after a function's result: exactly the effects its body incurs.</summary>
public sealed class EffectRow(SourceText file, Token keyword, IReadOnlyList<TypeArgument> effects) : Node(file)
{
    public Token Keyword { get; } = keyword;

    /// <summary>Each effect as a type, with the comma after it.</summary>
    public IReadOnlyList<TypeArgument> Effects { get; } = effects;

    public override IEnumerable<object?> Parts() => [Keyword, .. Effects];
}
