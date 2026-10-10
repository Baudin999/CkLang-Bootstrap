using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Hir;

/// <summary>The span of a node the HIR builds: the text an AST node spans in its file, or a synthetic span made from it.</summary>
public static class Spans
{
    /// <summary>The text <paramref name="node"/> spans, without its leading trivia, as a diagnostic points at it.</summary>
    public static HirSpan Of(Node node) => new(node.File, node.Span, Synthetic: false);

    /// <summary>A span in <paramref name="file"/> that no source writes as the node stands.</summary>
    public static HirSpan Synthetic(SourceText file, TextSpan span) => new(file, span, Synthetic: true);
}
