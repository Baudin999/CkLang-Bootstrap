using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`&lt;T&gt;(a: T, b: T) where T is i8 effect Panic -&gt; T`: the type of a function or an operator as written, its generics, its `where` clause and its effect row each when written. An operator writes its parameters and its result alone.</summary>
public sealed class HirSignature(HirSpan span, HirParameterList<HirTypeParameter>? generics, HirParameterList<HirValueParameter> parameters, HirWhere? @where, HirEffectRow? row, HirType returns) : HirNode(span)
{
    /// <summary>The type parameters, or null when none are written.</summary>
    public HirParameterList<HirTypeParameter>? Generics { get; } = generics;

    public HirParameterList<HirValueParameter> Parameters { get; } = parameters;

    public HirWhere? Where { get; } = @where;

    public HirEffectRow? Row { get; } = row;

    public HirType Returns { get; } = returns;

    /// <summary>
    /// The type it answers. The checker writes it; a tree it refused, or does not read, holds <see cref="ErrorType"/>:
    /// a method a trait declares, a Floor leaf and an operator, whose types are read where each is applied.
    /// </summary>
    public Slot<CkType> Result { get; } = Slot<CkType>.Abandonable(HirPass.Check, ErrorType.Instance);

    protected override IEnumerable<HirNode?> Parts() => [Generics, Parameters, Where, Row, Returns];

    protected override IEnumerable<IHirSlot> Slots() => [Result];
}
