namespace CkLang.Compiler.Parser.Ast;

/// <summary>The methods for the expressions that choose which block runs: an `if` by its condition, a `match` by its subject.</summary>
public interface IBranchingVisitor<out T>
{
    T VisitIf(IfExpression conditional);

    T VisitMatch(MatchExpression match);
}
