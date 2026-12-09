using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`type Int = i64`, or `type String&lt;size: Size&gt; = List&lt;byte, size: size&gt;` at the value parameters its head declares.</summary>
public sealed class HirAlias(HirSpan span, HirTypeHead<HirTypeParameter> head, HirType target) : HirItem(span)
{
    public HirTypeHead<HirTypeParameter> Head { get; } = head;

    public Token Name => Head.Name;

    public HirType Target { get; } = target;

    /// <summary>The alias it declares. The resolver writes it.</summary>
    public Slot<Symbol> Declares { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Head, Target];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitAlias(this);
}
