namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`data Shape { | Circle { r: Int } | Square }`, a union over records.</summary>
public sealed class HirData(HirSpan span, HirTypeHead head, IReadOnlyList<HirRecordDecl> variants) : HirItem(span)
{
    public HirTypeHead Head { get; } = head;

    public IReadOnlyList<HirRecordDecl> Variants { get; } = variants;

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitData(this);
}
