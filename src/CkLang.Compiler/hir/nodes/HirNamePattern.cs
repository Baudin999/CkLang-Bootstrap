using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A bare name, `None`, or `_`, which binds a value no code reads; on a type parameter guarded by traits it joins more names, as `Area and Sides`.</summary>
public sealed class HirNamePattern(HirSpan span, Token name, IReadOnlyList<HirJoinedName> joined) : HirPattern(span)
{
    public Token Name { get; } = name;

    /// <summary>Each name after the first, with its joiner.</summary>
    public IReadOnlyList<HirJoinedName> Joined { get; } = joined;

    /// <summary>The case it names, open, or the binding `_` declares. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <summary>
    /// For `_`, the function whose body holds the pattern; null for a case, which declares nothing, and where no
    /// function holds it, as in a constant's value. Lowering names a local by it. The resolver writes it, null included.
    /// </summary>
    public Slot<Symbol?> Owner { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [.. Joined];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    public override IEnumerable<(Token Name, Symbol Owner)> Owned() => Owner.Value is { } owner ? [(Name, owner)] : [];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol, Owner];

    public override T Accept<T>(IHirPatternVisitor<T> visitor) => visitor.VisitName(this);
}
