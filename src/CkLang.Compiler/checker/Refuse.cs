using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Resolve;

namespace CkLang.Compiler.Checker;

/// <summary>
/// How the checker points a refusal at the HIR: at a node's span, at a token of a node, or at an expression as it is
/// written, its parentheses included. A refusal is reported into the sink, and answers the stop of the step that
/// cannot go on from it.
/// </summary>
public static class Refuse
{
    public static ReportedRefusal At(ErrorSink sink, HirSpan at, string message, string help, string code) =>
        sink.Refuse(at.Id, message, help, code);

    /// <summary>A refusal at <paramref name="token"/>, which the node at <paramref name="node"/> holds.</summary>
    public static ReportedRefusal At(ErrorSink sink, HirSpan node, Token token, string message, string help, string code) =>
        sink.Refuse(node.File.Place(token.Span), message, help, code);

    /// <summary>A refusal at <paramref name="expression"/> as it is written, its outermost parentheses included.</summary>
    public static ReportedRefusal At(ErrorSink sink, HirExpression expression, string message, string help, string code) =>
        At(sink, Spans.Written(expression), message, help, code);

    /// <summary>A refusal of <paramref name="name"/>, written at <paramref name="at"/>, which closes on nothing: <see cref="Resolve.Unbound"/>.</summary>
    public static ReportedRefusal Unbound(ErrorSink sink, HirSpan at, Token name) =>
        At(sink, at, Resolve.Unbound.Message(name.Text), Resolve.Unbound.Help, Resolve.Unbound.Code);

    /// <summary>
    /// <paramref name="symbol"/>, or the stop of what reads it when it is a name the resolver refused, whose refusal is
    /// reported once already.
    /// </summary>
    public static Symbol Resolved(Symbol symbol) => symbol is UnresolvedSymbol ? throw new ReportedRefusal() : symbol;

    /// <summary><paramref name="type"/>, or the stop of what reads it when it is the type of what was refused, reported once already.</summary>
    public static CkType Usable(CkType type) => type.Refused() ? throw new ReportedRefusal() : type;
}
