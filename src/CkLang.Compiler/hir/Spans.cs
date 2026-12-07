using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Hir;

/// <summary>
/// The span of a node the HIR builds: the text an AST node spans in its file, or a synthetic span made from it, and
/// where an expression is written and the text the source writes there.
/// </summary>
public static class Spans
{
    /// <summary>
    /// The text <paramref name="node"/> spans, without its leading trivia, as a diagnostic points at it, and without the
    /// comma after an item of a list, which separates it from the next and is no part of it.
    /// </summary>
    public static HirSpan Of(Node node)
    {
        if (node is not ISeparated { Comma: { } comma })
        {
            return Written(node.File, node.Span);
        }

        var span = new TextSpan(node.Span.Start, node.LastTokenOtherThan(comma).Span.End);
        return Written(node.File, span);
    }

    /// <summary>A span in <paramref name="file"/> that the source writes as the node stands.</summary>
    public static HirSpan Written(SourceText file, TextSpan span) => new(file, span, Synthetic: false);

    /// <summary>A span in <paramref name="file"/> that no source writes as the node stands.</summary>
    public static HirSpan Synthetic(SourceText file, TextSpan span) => new(file, span, Synthetic: true);

    /// <summary>Where <paramref name="expression"/> is written, its outermost parentheses included.</summary>
    public static HirSpan Written(HirExpression expression) => expression.Parens.Value ?? expression.Span;

    /// <summary>The text the source writes at <paramref name="at"/>.</summary>
    public static string Text(HirSpan at) => at.File.Slice(at.Span);

    /// <summary>The text the source writes for <paramref name="expression"/>, its outermost parentheses included.</summary>
    public static string Text(HirExpression expression) => Text(Written(expression));
}
