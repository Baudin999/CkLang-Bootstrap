using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `trait Add&lt;A, B, R&gt; { fn add(a: A, b: B) -&gt; R }`, or `trait Foo&lt;T&gt; { bar: Int }`: its type parameters,
/// its fields and its methods. A trait has no run-time values, so a field it declares is a value parameter of every type
/// that implements it, whose value each impl fixes, as `bar: 3` of `impl Foo&lt;Point&gt; { bar: 3 }`. Its `where`
/// guards its type parameters, as `C is Collection` of `trait Cut&lt;C&gt; where C is Collection`: each method takes them
/// so guarded, and each impl gives it types that meet the guards.
/// </summary>
public sealed class HirTrait(HirSpan span, HirTypeHead<HirTypeParameter> head, HirTraitList? composes, HirWhere? @where, IReadOnlyList<HirTypeParameter> fields,
    IReadOnlyList<HirFn> methods) : HirItem(span)
{
    public HirTypeHead<HirTypeParameter> Head { get; } = head;

    public HirTraitList? Composes { get; } = composes;

    /// <summary>Its `where` clause, which guards its type parameters, or null.</summary>
    public HirWhere? Where { get; } = @where;

    /// <summary>Its fields, `bar: Int`, each a value parameter of the type that implements it, of the type its value is of.</summary>
    public IReadOnlyList<HirTypeParameter> Fields { get; } = fields;

    public IReadOnlyList<HirFn> Methods { get; } = methods;

    /// <summary>The trait it declares, with its methods. The resolver writes it.</summary>
    public Slot<Symbol> Declares { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Head, Composes, Where, .. Fields, .. Methods];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Head.Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitTrait(this);
}
