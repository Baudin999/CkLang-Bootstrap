using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.ToMir;

/// <summary>The refusal of a node tomir does not lower to MIR yet, which carries <see cref="ErrorCodes.NotLowered"/>.</summary>
public static class NotLowered
{
    public const string Rebuilt = "The back end is rebuilt as HIR to MIR to LIR, one slice at a time; tests/not-ported.txt lists what does not compile yet.";

    public static ReportedRefusal At(ErrorSink sink, HirExpression expression) =>
        Refuse.At(sink, expression, $"`{Refuse.Text(expression)}` does not lower to MIR yet", Rebuilt, ErrorCodes.NotLowered);

    public static ReportedRefusal At(ErrorSink sink, HirSpan at) =>
        Refuse.At(sink, at, $"`{Refuse.Text(at)}` does not lower to MIR yet", Rebuilt, ErrorCodes.NotLowered);

    /// <summary>A refusal at <paramref name="at"/> that says <paramref name="what"/> does not lower to MIR yet.</summary>
    public static ReportedRefusal At(ErrorSink sink, HirSpan at, string what) =>
        Refuse.At(sink, at, $"{what} does not lower to MIR yet", Rebuilt, ErrorCodes.NotLowered);
}
