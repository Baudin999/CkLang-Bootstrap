using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// What every kind of parameter writes: its name, and its type when written. Each kind says what it declares and holds
/// the slots that role needs: <see cref="HirFieldDecl"/>, <see cref="HirTypeParameter"/>,
/// <see cref="HirVariantParameter"/>, <see cref="HirValueParameter"/>, <see cref="HirLambdaParameter"/> and
/// <see cref="HirPatternValue"/>.
/// </summary>
public abstract class HirParameter(HirSpan span, Token name, HirType? type) : HirNode(span)
{
    public Token Name { get; } = name;

    public HirType? Type { get; } = type;

    protected override IEnumerable<HirNode?> Parts() => [Type];
}
