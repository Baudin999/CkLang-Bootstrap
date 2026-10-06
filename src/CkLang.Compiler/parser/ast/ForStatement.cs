using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`for n in l { body }`: the body runs once per element of l, or once per number below a known N.</summary>
public sealed class ForStatement(SourceText file, ForClause clause, Block body) : Statement(file)
{
    public ForClause Clause { get; } = clause;

    public Block Body { get; } = body;

    public override IEnumerable<object?> Parts() => [Clause, Body];

    public override void Accept(IStatementVisitor visitor) => visitor.VisitFor(this);
}
