using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A bare name, `None`, or `_`, which binds a value no code reads; on a type parameter guarded by traits it joins more names, as `Area and Sides`.</summary>
public sealed class HirNamePattern(HirSpan span, Token name, IReadOnlyList<HirJoinedName> joined) : HirPattern(span)
{
    public Token Name { get; } = name;

    /// <summary>Each name after the first, with its joiner.</summary>
    public IReadOnlyList<HirJoinedName> Joined { get; } = joined;

    protected override IEnumerable<HirNode?> Parts() => [.. Joined];

    public override T Accept<T>(IHirPatternVisitor<T> visitor) => visitor.VisitName(this);
}
