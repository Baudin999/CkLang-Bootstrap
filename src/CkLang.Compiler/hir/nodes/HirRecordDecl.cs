namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`record Name { field: Type }`, or a variant of a data type, `| Circle { r: Int }`.</summary>
public sealed class HirRecordDecl(HirSpan span, HirTypeHead head, HirParameterList? fields) : HirItem(span)
{
    public HirTypeHead Head { get; } = head;

    /// <summary>Its fields, or null for a variant without any.</summary>
    public HirParameterList? Fields { get; } = fields;

    protected override IEnumerable<HirNode?> Parts() => [Head, Fields];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitRecordDecl(this);
}
