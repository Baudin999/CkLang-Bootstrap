using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`record Name { field: Type }`, or a variant of a data type, `| Circle { r: Int }` or `| Some&lt;T&gt;`.</summary>
public sealed class HirRecordDecl(HirSpan span, HirTypeHead<HirVariantParameter> head, HirParameterList<HirFieldDecl>? fields) : HirItem(span)
{
    /// <summary>Its name, and the type parameters of its data type a variant lists; a record lists none.</summary>
    public HirTypeHead<HirVariantParameter> Head { get; } = head;

    /// <summary>Its fields, or null for a variant without any.</summary>
    public HirParameterList<HirFieldDecl>? Fields { get; } = fields;

    /// <summary>What it declares: a record, or a variant of its data type, each with its fields. The resolver writes it.</summary>
    public Slot<Symbol> Declares { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Head, Fields];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Head.Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitRecordDecl(this);
}
