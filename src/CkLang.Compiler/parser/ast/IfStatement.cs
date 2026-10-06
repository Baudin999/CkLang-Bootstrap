using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>An `if` whose value is unused: it needs no `else`, and its branches answer no value.</summary>
public sealed class IfStatement(SourceText file, IfExpression conditional) : Statement(file)
{
    public IfExpression If { get; } = conditional;

    public override IEnumerable<object?> Parts() => [If];

    public override void Accept(IStatementVisitor visitor) => visitor.VisitIf(this);
}
