namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`| pattern where T is P =&gt; body`, one arm of a match.</summary>
public sealed class HirMatchArm(HirSpan span, HirPattern pattern, HirWhere? @where, HirBlock body) : HirNode(span)
{
    public HirPattern Pattern { get; } = pattern;

    public HirWhere? Where { get; } = @where;

    public HirBlock Body { get; } = body;

    /// <summary>
    /// The name its pattern binds the one value of a variant to, as `slot` of `Some(slot)`, without a type it tests, or
    /// null for any other pattern: in a `mut match`, the name the filled slot is bound to where it lies.
    /// </summary>
    public HirBindingPattern? Slot =>
        Pattern is HirVariantPattern { Values.Fields: [{ Pattern: HirBindingPattern { Type: null } slot }] } ? slot : null;

    protected override IEnumerable<HirNode?> Parts() => [Pattern, Where, Body];
}
