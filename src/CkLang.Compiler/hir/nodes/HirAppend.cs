using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`mut xs with xs ++ [a, b];`, the one spelling of an append, in core terms: each element of <see cref="Added"/> is appended to the target in order.</summary>
public sealed class HirAppend(HirSpan span, Token? assigned, HirExpression target, HirExpression extended, HirList added)
    : HirWriting(span, assigned, target)
{
    /// <summary>The left of the `++`, which must be the target: the checker's refusal quotes it.</summary>
    public HirExpression Extended { get; } = extended;

    public HirList Added { get; } = added;

    protected override IEnumerable<HirNode?> Parts() => [Target, Extended, Added];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitAppend(this);
}
