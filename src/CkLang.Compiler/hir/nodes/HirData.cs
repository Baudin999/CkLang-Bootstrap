using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`data Shape { | Circle { r: Int } | Square }`, a union over records.</summary>
public sealed class HirData(HirSpan span, HirTypeHead<HirTypeParameter> head, IReadOnlyList<HirVariant> variants) : HirItem(span), IHirValueType
{
    public HirTypeHead<HirTypeParameter> Head { get; } = head;

    public IReadOnlyList<HirVariant> Variants { get; } = variants;

    /// <summary>The data type it declares, with its variants. The resolver writes it.</summary>
    public Slot<Symbol> Declares { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Head, .. Variants];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Head.Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitData(this);
}
