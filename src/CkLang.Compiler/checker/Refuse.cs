using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// How the checker points a refusal at the HIR: at a node's span, at a token of a node, or at an expression as it is
/// written, its parentheses included, and the text a message quotes from each. A refusal is reported into the sink,
/// and answers the stop of the step that cannot go on from it.
/// </summary>
public static class Refuse
{
    public static ReportedRefusal At(ErrorSink sink, HirSpan at, string message, string help, string? code = null) =>
        sink.Refuse(at.Id, message, help, code);

    /// <summary>A refusal at <paramref name="token"/>, which the node at <paramref name="node"/> holds.</summary>
    public static ReportedRefusal At(ErrorSink sink, HirSpan node, Token token, string message, string help, string? code = null) =>
        sink.Refuse(node.File.Place(token.Span), message, help, code);

    /// <summary>A refusal at <paramref name="expression"/> as it is written, its outermost parentheses included.</summary>
    public static ReportedRefusal At(ErrorSink sink, HirExpression expression, string message, string help, string? code = null) =>
        At(sink, Written(expression), message, help, code);

    /// <summary>Where <paramref name="expression"/> is written, its outermost parentheses included.</summary>
    public static HirSpan Written(HirExpression expression) => expression.Parens.Value ?? expression.Span;

    /// <summary>The text the source writes at <paramref name="at"/>.</summary>
    public static string Text(HirSpan at) => at.File.Slice(at.Span);

    /// <summary>The text the source writes for <paramref name="expression"/>, its outermost parentheses included.</summary>
    public static string Text(HirExpression expression) => Text(Written(expression));

    /// <summary>
    /// <paramref name="symbol"/>, or the stop of what reads it when it is a name the resolver refused, whose refusal is
    /// reported once already.
    /// </summary>
    public static Symbol Resolved(Symbol symbol) => symbol is UnresolvedSymbol ? throw new ReportedRefusal() : symbol;

    /// <summary><paramref name="type"/>, or the stop of what reads it when it is the type of what was refused, reported once already.</summary>
    public static CkType Usable(CkType type) => type.Refused() ? throw new ReportedRefusal() : type;
}
