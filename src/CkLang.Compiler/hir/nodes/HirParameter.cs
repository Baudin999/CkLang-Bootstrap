using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// What every kind of parameter writes: its name, and its type where one is written. Each kind says whether its type is
/// required, what it declares, and holds the slots that role needs: <see cref="HirFieldDecl"/>,
/// <see cref="HirTypeParameter"/>, <see cref="HirVariantParameter"/>, <see cref="HirValueParameter"/>,
/// <see cref="HirLambdaParameter"/> and <see cref="HirPatternValue"/>.
/// </summary>
public abstract class HirParameter(HirSpan span, Token name) : HirNode(span)
{
    public Token Name { get; } = name;

    /// <summary>Its type, or null where its kind lets it leave the type out; a kind that requires one answers it non-null.</summary>
    public abstract HirType? Type { get; }

    protected override IEnumerable<HirNode?> Parts() => [Type];
}
