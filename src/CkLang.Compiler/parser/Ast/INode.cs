namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// Every AST node. <see cref="Source"/> is the exact source text the node spans, its leading trivia included, and
/// <see cref="ToString"/> rebuilds that text from the tree. The two are equal: the round trip is exact.
/// </summary>
public interface INode
{
    string Source { get; }

    string ToString();
}
