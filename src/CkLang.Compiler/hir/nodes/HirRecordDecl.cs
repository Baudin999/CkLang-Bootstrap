using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `record Name { field: Type }` or `record Pair&lt;A, B&gt; { first: A, second: B }`: a record a program declares,
/// with the type parameters its head declares, and one field or more; or the record of a state, whose fields a `let`
/// writes.
/// </summary>
public sealed class HirRecordDecl(HirSpan span, HirTypeHead<HirTypeParameter> head, HirParameterList<HirFieldDecl> fields, bool state = false)
    : HirValueType(span, head), IHirRecord
{
    public Token Name => Head.Name;

    /// <summary>Whether it is the record of a state, an actor's or a mock's, whose fields `let` writes, so it sets their types.</summary>
    public bool State { get; } = state;

    public override CkType Instance(IReadOnlyList<CkType> arguments) =>
        new RecordType(Name.Text, arguments) { Parts = DataType.PartsOf(Head.Generics?.Parameters ?? []) };

    public HirParameterList<HirFieldDecl> Fields { get; } = fields;

    HirParameterList<HirFieldDecl>? IHirRecord.Fields => Fields;

    /// <summary>The record it declares, with its fields. The resolver writes it.</summary>
    public Slot<Symbol> Declares { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Head, Fields];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitRecordDecl(this);
}
