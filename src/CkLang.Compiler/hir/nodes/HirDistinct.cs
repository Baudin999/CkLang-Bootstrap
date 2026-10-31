using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `newtype Meters = Int` or `newtype Decimal&lt;places: Size&gt; = i64`, a distinct type with the representation of the
/// type it names, and the value parameters its head declares.
/// </summary>
public sealed class HirDistinct(HirSpan span, HirTypeHead<HirTypeParameter> head, HirType representation) : HirItem(span)
{
    public HirTypeHead<HirTypeParameter> Head { get; } = head;

    public Token Name => Head.Name;

    public HirType Representation { get; } = representation;

    /// <summary>The distinct type it declares. The resolver writes it.</summary>
    public Slot<Symbol> Declares { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Head, Representation];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitDistinct(this);
}
