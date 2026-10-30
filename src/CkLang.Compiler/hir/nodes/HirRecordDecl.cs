using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `record Name { field: Type }` or `record Pair&lt;A, B&gt; { first: A, second: B }`: a record a program declares,
/// with the type parameters its head declares, and one field or more.
/// </summary>
public sealed class HirRecordDecl(HirSpan span, HirTypeHead<HirTypeParameter> head, HirParameterList<HirFieldDecl> fields)
    : HirItem(span), IHirRecord, IHirValueType
{
    /// <summary>Its name, and the type parameters it declares.</summary>
    public HirTypeHead<HirTypeParameter> Head { get; } = head;

    public Token Name => Head.Name;

    public HirParameterList<HirFieldDecl> Fields { get; } = fields;

    HirParameterList<HirFieldDecl>? IHirRecord.Fields => Fields;

    /// <summary>The record it declares, with its fields. The resolver writes it.</summary>
    public Slot<Symbol> Declares { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Head, Fields];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitRecordDecl(this);
}
