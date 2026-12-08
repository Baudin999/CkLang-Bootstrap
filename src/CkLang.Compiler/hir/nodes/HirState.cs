using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `state Tally { let mut count: Int = 0; }`: the fields the type <see cref="Name"/> holds once, in static data, which
/// the methods of each impl that names it in its <see cref="HirImpl.State"/> read and write by their bare names, and no
/// other code. An `actor` desugars its fields into one.
/// </summary>
public sealed class HirState(HirSpan span, Token name, IReadOnlyList<HirStateField> fields) : HirItem(span)
{
    /// <summary>The type whose state it is.</summary>
    public Token Name { get; } = name;

    /// <summary>Its fields, in source order.</summary>
    public IReadOnlyList<HirStateField> Fields { get; } = fields;

    protected override IEnumerable<HirNode?> Parts() => [.. Fields];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitState(this);
}
