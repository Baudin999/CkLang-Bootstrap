using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A pattern of one bare name, which may join more names after it, as `Area and Sides` on a type parameter guarded by
/// traits: `_`, a <see cref="HirDiscardPattern"/>, or any other name, a <see cref="HirCasePattern"/>. The name alone
/// tells them apart, so the builder makes one or the other.
/// </summary>
public abstract class HirBarePattern(HirSpan span, Token name, IReadOnlyList<HirJoinedName> joined) : HirPattern(span)
{
    public Token Name { get; } = name;

    /// <summary>Each name after the first, with its joiner.</summary>
    public IReadOnlyList<HirJoinedName> Joined { get; } = joined;

    protected override IEnumerable<HirNode?> Parts() => [.. Joined];
}
