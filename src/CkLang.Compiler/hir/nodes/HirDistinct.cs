using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `newtype Meters = Int derive(Add, Ord)` or `newtype Decimal&lt;places: Size&gt; = i64`, a distinct type with the
/// representation of the type it names, the value parameters its head declares, and the traits of its representation
/// it inherits: each of <see cref="Derived"/>, or every one when it <see cref="DerivesAll"/>, `derive(*)`.
/// </summary>
public sealed class HirDistinct(HirSpan span, HirTypeHead<HirTypeParameter> head, HirType representation, IReadOnlyList<HirNamedType> derived, bool derivesAll) : HirItem(span)
{
    public HirTypeHead<HirTypeParameter> Head { get; } = head;

    public Token Name => Head.Name;

    public HirType Representation { get; } = representation;

    /// <summary>Each trait its `derive(…)` names, whose symbol the resolver writes; none for `derive(*)` or no `derive`.</summary>
    public IReadOnlyList<HirNamedType> Derived { get; } = derived;

    /// <summary>Whether it writes `derive(*)`, which inherits every impl its representation has.</summary>
    public bool DerivesAll { get; } = derivesAll;

    /// <summary>The distinct type it declares. The resolver writes it.</summary>
    public Slot<Symbol> Declares { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The representation where each value parameter stands for itself, as `Decimal&lt;places: p&gt;` of `newtype
    /// Price&lt;p: Size&gt; = Decimal&lt;places: p&gt;`, which the checker resolves once, the first time it names the
    /// newtype. It holds null where the declaration was refused, so each place that names it resolves it again and
    /// meets the refusal itself.
    /// </summary>
    public Slot<CkType?> Standing { get; } = new(HirPass.Check, null);

    protected override IEnumerable<HirNode?> Parts() => [Head, Representation, .. Derived];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares, Standing];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitDistinct(this);
}
