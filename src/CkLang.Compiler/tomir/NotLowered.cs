using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.ToMir;

/// <summary>The refusal of a node tomir does not lower to MIR yet, which carries <see cref="ErrorCodes.NotLowered"/>.</summary>
public static class NotLowered
{
    public const string Rebuilt = "The back end is rebuilt as HIR to MIR to LIR, one slice at a time; tests/not-ported.txt lists what does not compile yet.";

    public static DiagnosticException At(HirExpression expression) =>
        Refuse.At(expression, $"`{Refuse.Text(expression)}` does not lower to MIR yet", Rebuilt, ErrorCodes.NotLowered);

    public static DiagnosticException At(HirSpan at) =>
        Refuse.At(at, $"`{Refuse.Text(at)}` does not lower to MIR yet", Rebuilt, ErrorCodes.NotLowered);

    /// <summary>A refusal at <paramref name="at"/> that says <paramref name="what"/> does not lower to MIR yet.</summary>
    public static DiagnosticException At(HirSpan at, string what) =>
        Refuse.At(at, $"{what} does not lower to MIR yet", Rebuilt, ErrorCodes.NotLowered);
}
