using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `state Tally { let mut count: Int = 0; }`: the state of the actor <see cref="Name"/>, which the methods of each impl
/// that names it in its <see cref="HirImpl.State"/> read and write by the bare names of its fields, or of a mock, which
/// its functions read and write so, and no other code. The program holds it once, in static data, as one object of
/// <see cref="Record"/>: its fields in order, each at the offset the layout layer gives it, the object on cache lines of
/// its own.
/// </summary>
public sealed class HirState(HirSpan span, Token name, IReadOnlyList<HirStateField> fields, HirRecordDecl record) : HirItem(span)
{
    /// <summary>The name of <see cref="Record"/>: the actor whose state it is, or `StdioConsole::mock`.</summary>
    public Token Name { get; } = name;

    /// <summary>Its fields, in the order of the record's.</summary>
    public IReadOnlyList<HirStateField> Fields { get; } = fields;

    /// <summary>The record it is one object of, one field for each of <see cref="Fields"/>, in their order.</summary>
    public HirRecordDecl Record { get; } = record;

    protected override IEnumerable<HirNode?> Parts() => [.. Fields];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitState(this);
}
