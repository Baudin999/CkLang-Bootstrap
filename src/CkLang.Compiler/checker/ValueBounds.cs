using System.Numerics;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The bounds a function's `where` states on its value parameters, as `q >= p and q - p <= 18`, held by each instance
/// the program makes of it. An instance knows the number of every value parameter, so the size arithmetic decides
/// each comparison without running anything; one it cannot decide is refused, never guessed.
/// </summary>
public static class ValueBounds
{
    /// <summary>
    /// The first comparison the instance of <paramref name="fn"/> at <paramref name="instance"/> does not hold, its
    /// numbers read by <paramref name="resolver"/>: of its own `where`, then, for a method of an impl, of the `where` of
    /// the trait's method it answers, which holds for every impl. Null when it holds every one.
    /// </summary>
    public static HirComparison? Unheld(HirFn fn, Substitution instance, TypeResolver resolver, HirPhase phase, ErrorSink sink)
    {
        if (Unheld(fn, instance, resolver, sink) is { } own)
        {
            return own;
        }

        if (fn.Declares.Value is not ImplMethodSymbol { Impl: var impl })
        {
            return null;
        }

        var declared = ImplSignatures.Declared(TraitRoster.TraitOf(impl), fn);
        IReadOnlyList<CkType?> answered = [.. ImplSignatures.Answered(impl, declared, fn, phase).Select(type => type?.Accept(instance))];
        return Unheld(declared, Substitution.At(declared, answered), resolver, sink);
    }

    /// <summary>
    /// The first comparison of the `where` of <paramref name="fn"/> that its instance at <paramref name="instance"/>
    /// does not hold, its numbers read by <paramref name="resolver"/>; null when it holds every one.
    /// </summary>
    private static HirComparison? Unheld(HirFn fn, Substitution instance, TypeResolver resolver, ErrorSink sink)
    {
        var bounds = fn.Signature.Where?.Bounds ?? [];
        if (bounds.Count == 0)
        {
            return null;
        }

        var numbers = resolver.Within(fn).Narrowed(instance);
        foreach (var comparison in bounds)
        {
            var difference = numbers.Number(comparison.Left).Minus(numbers.Number(comparison.Right));
            if (difference.Constant is not { } known)
            {
                throw Refuse.At(sink, comparison.Span, $"the bound `{Spans.Text(comparison.Span)}` names a number this instance does not know",
                    "Bound value parameters every instance gives a number.", ErrorCodes.BoundForm);
            }

            if (!Holds(comparison.Glyph, known))
            {
                return comparison;
            }
        }

        return null;
    }

    /// <summary>Whether a comparison written as <paramref name="written"/> holds where its left side less its right is <paramref name="difference"/>.</summary>
    private static bool Holds(string written, BigInteger difference) => written switch
    {
        "<" => difference < 0,
        "<=" => difference <= 0,
        ">" => difference > 0,
        ">=" => difference >= 0,
        "==" => difference == 0,
        "!=" => difference != 0,
        _ => throw new InvalidOperationException($"compiler bug: `{written}` is no comparison the resolver lets a bound write"),
    };
}
