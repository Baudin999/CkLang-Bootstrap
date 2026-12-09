using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `distance(g, 1, 6) |&gt; double |&gt; describe`: a value, then one step or more, each after its `|&gt;`. The pipe
/// binds looser than any operator and than a lambda's `=&gt;`, so a lambda step's body ends at the next `|&gt;`.
/// </summary>
public sealed class PipeExpression(SourceText file, Expression operand, IReadOnlyList<PipeStep> steps) : Expression(file)
{
    /// <summary>The value the chain starts with.</summary>
    public Expression Operand { get; } = operand;

    public IReadOnlyList<PipeStep> Steps { get; } = steps;

    public override IEnumerable<object?> Parts() => [Operand, .. Steps];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitPipe(this);
}
