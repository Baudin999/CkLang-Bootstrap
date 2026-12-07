using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Holds the function a module's `.ck` files give a body to the signature its header declares, so the header, the
/// module's public surface, cannot drift from it: the same parameter and result types, through the one contract check
/// <see cref="ImplSignatures.Mismatch"/>, the same effects in its row, and the same recursion bound. Each is refused at
/// the body's name.
/// </summary>
public static class HeaderSignatures
{
    private const string Help = "A function takes, answers, uses and recurses exactly as its module's header declares it: write the two signatures alike.";

    /// <summary>
    /// Refuses <paramref name="body"/>, a function of <paramref name="module"/>, into <paramref name="sink"/> when it is
    /// not what <paramref name="signature"/>, its header's, declares, as the steps of <paramref name="phase"/> wrote both;
    /// <paramref name="checker"/> reads the signature's recursion bound.
    /// </summary>
    public static void Require(HirFn signature, HirFn body, string module, TypeChecker checker, HirPhase phase, ErrorSink sink)
    {
        var name = $"{module}::{body.Name.Text}";
        if (ImplSignatures.Mismatch(signature, body, [], phase) is var (found, wanted))
        {
            throw Refuse.At(sink, body.Span, body.Name, $"`{name}` is `{found}`, but its header declares it as `{wanted}`", Help,
                ErrorCodes.HeaderMismatch);
        }

        var row = Row(body);
        var declared = Row(signature);
        if (!row.SetEquals(declared))
        {
            throw Refuse.At(sink, body.Span, body.Name,
                $"`{name}` names {Effects(row)} in its row, but its header names {Effects(declared)}", Help, ErrorCodes.HeaderMismatch);
        }

        checker.Recursion(signature);
        if (Levels(signature, phase) != Levels(body, phase))
        {
            throw Refuse.At(sink, body.Span, body.Name, $"`{name}` is {Recursion(body)}, but its header declares it {Recursion(signature)}", Help,
                ErrorCodes.HeaderMismatch);
        }
    }

    /// <summary>
    /// The effects the row of <paramref name="fn"/> names, each an effect the resolver settled by its bare name; a name it
    /// refused stops the step, refused once already.
    /// </summary>
    private static HashSet<EffectSymbol> Row(HirFn fn)
    {
        var row = new HashSet<EffectSymbol>(ReferenceEqualityComparer.Instance);
        foreach (var entry in fn.Signature.Row?.Effects ?? [])
        {
            row.Add((EffectSymbol)Refuse.Resolved(entry.Segments[0].Symbol.Value));
        }

        return row;
    }

    /// <summary>The most levels <paramref name="fn"/> recurses, its step read from its `rec&lt;N&gt;`, or null without one.</summary>
    private static Int128? Levels(HirFn fn, HirPhase phase)
    {
        if (fn.Rec is null)
        {
            return null;
        }

        return fn.Levels.Read(phase);
    }

    private static string Effects(IReadOnlyCollection<EffectSymbol> row)
    {
        if (row.Count == 0)
        {
            return "no effect";
        }

        return string.Join(", ", row.Select(effect => $"`{effect.Effect.Name.Text}`").Order(StringComparer.Ordinal));
    }

    private static string Recursion(HirFn fn)
    {
        if (fn.Rec is not { } rec)
        {
            return "without `rec`";
        }

        return $"`rec<{Spans.Text(rec)}>`";
    }
}
