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
/// that uses it, and an effect the row names but the body never uses at its name. A call of an operation whose stdlib
/// provider the call reaches in place is no site, and nor is a stdlib call of an operation, which each program wires to
/// its provider; each uses its effect as a site does, so the stdlib's rows hold as a project's do. A test has `Assert`
/// in its row without writing it, and the body of a test need not use it. Which effect a row names, the resolver
/// settled, and refused where it names none.
/// </summary>
public static class EffectRows
{
    private const string CallUses = "this call uses";

    public static void Require(HirFn fn, IReadOnlyList<CallSite> sites, IEnumerable<(HirExpression Argument, HirFn Function)> passed,
        IReadOnlyList<(string Effect, HirExpression At)> unsited, ErrorSink sink)
    {
        var row = Row(fn);
        var incurred = new HashSet<string>(StringComparer.Ordinal);
        foreach (var site in sites)
        {
            if (site.Through is { Effect: { } effect })
            {
                Require(fn, row, effect, site.Call, CallUses, sink);
                incurred.Add(effect);
            }
        }

        foreach (var (effect, at) in unsited)
        {
            Require(fn, row, effect, at, CallUses, sink);
            incurred.Add(effect);
        }

        foreach (var (argument, function) in passed)
        {
            foreach (var effect in Row(function))
            {
                Require(fn, row, effect, argument, $"`{function.Name.Text}`, passed here, uses", sink);
                incurred.Add(effect);
            }
        }

        if (Written(fn).FirstOrDefault(named => !incurred.Contains(named.Text)) is { } idle)
        {
            throw Refuse.At(sink, fn.Span, idle, $"`{fn.Called}` names the effect `{idle.Text}`, but its body calls none of its operations",
                $"A row names exactly the effects its own body calls; remove `{idle.Text}`.", ErrorCodes.IdleEffect);
        }
    }

    /// <summary>Refuses <paramref name="at"/>, which <paramref name="uses"/> <paramref name="effect"/>, unless the row of <paramref name="fn"/> names it.</summary>
    private static void Require(HirFn fn, IReadOnlyList<string> row, string effect, HirExpression at, string uses, ErrorSink sink)
    {
        if (!row.Contains(effect, StringComparer.Ordinal))
        {
            throw Refuse.At(sink, at, $"{uses} the effect `{effect}`, which the row of `{fn.Called}` does not name",
                $"Name it in the row, before the result: `fn {fn.Called}(…) effect {effect} -> …`.", ErrorCodes.MissingEffect);
        }
    }

    /// <summary>
    /// Each effect the row of <paramref name="fn"/> has, by name: those it writes, and for a test `Assert`, which every
    /// test has without writing it.
    /// </summary>
    private static IReadOnlyList<string> Row(HirFn fn)
    {
        var row = Written(fn).Select(named => named.Text).ToList();
        if (fn.Test)
        {
            row.Add(Syntax.AssertEffect);
        }

        return row;
    }

    /// <summary>Each effect the row of <paramref name="fn"/> writes, by its bare name, which the resolver settled.</summary>
    public static IReadOnlyList<Token> Written(HirFn fn) => [.. fn.Signature.Row?.Effects.Select(entry =>
        entry.Segments is [var bare] && Refuse.Resolved(bare.Symbol.Value) is EffectSymbol ? bare.Name : throw new ReportedRefusal()) ?? []];
}
