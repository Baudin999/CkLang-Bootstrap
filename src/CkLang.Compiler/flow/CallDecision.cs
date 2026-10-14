using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Flow;

/// <summary>
/// How one call site lowers and why. A substituted call lowers to the constant it <see cref="Folds"/> to when it is
/// known; otherwise the argument of each parameter in <see cref="Slots"/> lowers once, into a slot.
/// </summary>
public sealed record CallDecision(CallSite Site, string Reason, CallKind Kind, Int128? Folds, IReadOnlySet<HirValueParameter> Slots)
{
    private const string Separator = ", ";

    /// <summary>
    /// The line `ckc flow` prints, as in `main 6:20 double  substituted: leaf, folds to 20`,
    /// `main 4:4 first  inlined: single call site` or `main 14:17 sum  wrapped as fn sum.2: called from 2 sites`. A
    /// wrapped call names each specialization lowering made it enter, in <paramref name="entered"/>. A call to an
    /// operation names the function that answers it, as in `main 3:30 Quad::four -> Fixed::four`, and a call to a
    /// parameter of type `Fn` the function passed to it, as in `count 5:10 keep -> isEven`.
    /// </summary>
    public string Line(IReadOnlyList<string> entered)
    {
        var call = Site.Call.Span;
        var (line, column) = call.File.Position(call.Span.Start);
        var decision = Kind == CallKind.Wrap ? $"wrapped as fn {string.Join(Separator, entered)}: {Reason}"
            : Kind == CallKind.Inline ? $"inlined: {Reason}"
            : $"substituted: {Reason}";
        var written = call.File.Slice(Site.Call.Callee.Span.Span);
        var callee = Site.Through is { } through ? $"{written} -> {through.Provider}::{Site.Callee.Name.Text}"
            : Site.Applied is not null ? $"{written} -> {Site.Callee.Name.Text}"
            : written;
        return $"{Site.Caller.Name.Text} {line}:{column} {callee}  {decision}";
    }
}
