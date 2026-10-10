using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`trait Add&lt;A, B, R&gt; { fn add(a: A, b: B) -&gt; R }`.</summary>
public sealed class HirTrait(HirSpan span, HirTypeHead<HirTypeParameter> head, HirComposes? composes, IReadOnlyList<HirFn> methods) : HirItem(span)
{
    public HirTypeHead<HirTypeParameter> Head { get; } = head;

    public HirComposes? Composes { get; } = composes;

    public IReadOnlyList<HirFn> Methods { get; } = methods;

    /// <summary>The trait it declares, with its methods. The resolver writes it.</summary>
    public Slot<Symbol> Declares { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Head, Composes, .. Methods];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Head.Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitTrait(this);
}
