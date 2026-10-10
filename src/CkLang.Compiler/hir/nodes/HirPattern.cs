namespace CkLang.Compiler.Hir.Nodes;

/// <summary>What an arm or a type test matches: an integer, a variant with its values or fields, a bare name, a binding with its type, or names joined on a guarded type parameter.</summary>
public sealed class HirPattern : HirNode
{
    public HirInteger? Literal { get; init; }

    /// <summary>The variant named other than bare, as `Some` in `Some(v)`; else null.</summary>
    public IReadOnlyList<HirPathSegment>? Path { get; init; }

    /// <summary>`(v)` or `{ a, b }`, the values or fields it binds; else null.</summary>
    public HirParameterList? Values { get; init; }

    /// <summary>A bare name, as `None` or `_`, or a binding with its type, as `n: Shape`.</summary>
    public HirParameter? Bare { get; init; }

    /// <summary>Each name after the bare one, with its joiner.</summary>
    public required IReadOnlyList<HirJoinedName> Joined { get; init; }
}
