using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`newtype List&lt;T, size: Size&gt;`, whose traits come from impls.</summary>
public sealed class HirNewtype(HirSpan span, HirTypeHead<HirTypeParameter> head) : HirItem(span)
{
    public HirTypeHead<HirTypeParameter> Head { get; } = head;

    /// <summary>The newtype it declares. The resolver writes it.</summary>
    public Slot<Symbol> Declares { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Head];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Head.Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitNewtype(this);
}
