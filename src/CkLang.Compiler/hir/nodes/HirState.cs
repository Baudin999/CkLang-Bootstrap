using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `state Tally { let mut count: Int = 0; }`: the state of the actor <see cref="Name"/>, which the methods of each impl
/// that names it in its <see cref="HirImpl.State"/> read and write by the bare names of its fields, and no other code.
/// The program holds it once, in static data, as one object of <see cref="Record"/>, the record the actor is: its
/// fields in order, each at the offset the layout layer gives it, the object on cache lines of its own.
/// </summary>
public sealed class HirState(HirSpan span, Token name, IReadOnlyList<HirStateField> fields, HirRecordDecl record) : HirItem(span)
{
    /// <summary>The type whose state it is.</summary>
    public Token Name { get; } = name;

    /// <summary>Its fields, in the order of the record's.</summary>
    public IReadOnlyList<HirStateField> Fields { get; } = fields;

    /// <summary>The record the actor is, one field for each of <see cref="Fields"/>, in their order.</summary>
    public HirRecordDecl Record { get; } = record;

    protected override IEnumerable<HirNode?> Parts() => [.. Fields];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitState(this);
}
