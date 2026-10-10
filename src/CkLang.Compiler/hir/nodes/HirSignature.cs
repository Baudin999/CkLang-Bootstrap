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

    protected override IEnumerable<HirNode?> Parts() => [Generics, Parameters, Where, Row, Returns];
}
