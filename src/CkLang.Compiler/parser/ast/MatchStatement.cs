using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>A `match` whose value is unused: none of its arms answers a value.</summary>
public sealed class MatchStatement(SourceText file, MatchExpression match) : Statement(file)
{
    public MatchExpression Match { get; } = match;

    public override IEnumerable<object?> Parts() => [Match];

    public override void Accept(IStatementVisitor visitor) => visitor.VisitMatch(this);
}
