using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Holds a function's effect row to exactly the effects its own body uses: the effect of each operation it calls.
/// Rows are direct, so calling a function whose row names an effect does not put that effect in the caller's row;
/// transitive rows would stack through every part of the application. A function passed by its name, as in
/// `count(isEven, xs)`, runs for whoever passed it, so the passer's row names each effect the passed function's row
/// names, and the function it is passed to names none of them. A missing effect is refused at the call or the name
/// that uses it, and an effect the row names but the body never uses at its name. Which effect a row names, the
/// resolver settled, and refused where it names none.
/// </summary>
public static class EffectRows
{
    private const string CallUses = "this call uses";

    public static void Require(HirFn fn, IReadOnlyList<CallSite> sites, IEnumerable<(HirExpression Argument, HirFn Function)> passed, ErrorSink sink)
    {
        var row = Names(fn);
        var incurred = new HashSet<string>(StringComparer.Ordinal);
        foreach (var site in sites)
        {
            if (site.Through is { Effect: { } effect })
            {
                Require(fn, row, effect, site.Call, CallUses, sink);
                incurred.Add(effect);
            }
        }

        foreach (var (argument, function) in passed)
        {
            foreach (var effect in Names(function))
            {
                Require(fn, row, effect.Text, argument, $"`{function.Name.Text}`, passed here, uses", sink);
                incurred.Add(effect.Text);
            }
        }

        if (row.FirstOrDefault(named => !incurred.Contains(named.Text)) is { } idle)
        {
            throw Refuse.At(sink, fn.Span, idle, $"`{fn.Name.Text}` names the effect `{idle.Text}`, but its body calls none of its operations",
                $"A row names exactly the effects its own body calls; remove `{idle.Text}`.", ErrorCodes.IdleEffect);
        }
    }

    /// <summary>Refuses <paramref name="at"/>, which <paramref name="uses"/> <paramref name="effect"/>, unless the row of <paramref name="fn"/> names it.</summary>
    private static void Require(HirFn fn, IReadOnlyList<Token> row, string effect, HirExpression at, string uses, ErrorSink sink)
    {
        if (row.All(named => named.Text != effect))
        {
            throw Refuse.At(sink, at, $"{uses} the effect `{effect}`, which the row of `{fn.Name.Text}` does not name",
                $"Name it in the row, before the result: `fn {fn.Name.Text}(…) effect {effect} -> …`.", ErrorCodes.MissingEffect);
        }
    }

    /// <summary>Each effect the row of <paramref name="fn"/> names by its bare name, which the resolver settled.</summary>
    private static IReadOnlyList<Token> Names(HirFn fn) => [.. fn.Signature.Row?.Effects.Select(entry =>
        entry.Segments is [var bare] && Refuse.Resolved(bare.Symbol.Value) is EffectSymbol ? bare.Name : throw new ReportedRefusal()) ?? []];
}
