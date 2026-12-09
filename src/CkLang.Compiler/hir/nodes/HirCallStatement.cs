namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `greet("world");`, a call written as a statement, or `n |&gt; log;`, a pipe, whose result no one reads. The checker
/// refuses it unless it answers Unit.
/// </summary>
public sealed class HirCallStatement(HirSpan span, HirExpression performed) : HirStatement(span)
{
    /// <summary>What the statement performs: a call, a <see cref="HirCall"/>, or a pipe, a <see cref="HirPipe"/>.</summary>
    public HirExpression Performed { get; } = Performs(performed);

    protected override IEnumerable<HirNode?> Parts() => [Performed];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitCallStatement(this);

    /// <summary><paramref name="performed"/>, refused unless it is a call or a pipe.</summary>
    private static HirExpression Performs(HirExpression performed)
    {
        if (performed is HirCall or HirPipe)
        {
            return performed;
        }

        throw new InvalidOperationException($"compiler bug: a call statement performs a call or a pipe, never a {performed.GetType().Name}");
    }
}
