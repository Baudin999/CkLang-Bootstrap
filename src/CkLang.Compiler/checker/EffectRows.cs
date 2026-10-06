using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Holds a function's effect row to exactly the effects its own body uses: the effect of each operation it calls.
/// Rows are direct, so calling a function whose row names an effect does not put that effect in the caller's row;
/// transitive rows would stack through every part of the application. A missing effect is refused at the call that
/// uses it, and an effect the row names but the body never uses at its name.
/// </summary>
public static class EffectRows
{
    public static void Require(FnDecl fn, IReadOnlyList<CallSite> sites, Effects effects)
    {
        var row = Names(fn);
        if (row.FirstOrDefault(named => !effects.Declares(named.Text)) is { } unknown)
        {
            throw new DiagnosticException(fn.File, unknown.Span, $"`{fn.Name.Text}` names `{unknown.Text}` in its row, which is no effect",
                "Name an effect a module of this project declares.", code: ErrorCodes.UnknownEffect);
        }

        var incurred = new HashSet<string>(StringComparer.Ordinal);
        foreach (var site in sites)
        {
            if (site.Through is { } through)
            {
                Require(fn, row, through.Effect, site.Call);
                incurred.Add(through.Effect);
            }
        }

        if (row.FirstOrDefault(named => !incurred.Contains(named.Text)) is { } idle)
        {
            throw new DiagnosticException(fn.File, idle.Span, $"`{fn.Name.Text}` names the effect `{idle.Text}`, but its body calls none of its operations",
                $"A row names exactly the effects its own body calls; remove `{idle.Text}`.", code: ErrorCodes.IdleEffect);
        }
    }

    private static void Require(FnDecl fn, IReadOnlyList<Token> row, string effect, CallExpression call)
    {
        if (row.All(named => named.Text != effect))
        {
            throw new DiagnosticException(call.File, call.Span,
                $"this call uses the effect `{effect}`, which the row of `{fn.Name.Text}` does not name",
                $"Name it in the row: `fn {fn.Name.Text}(…) -> … effect {effect}`.", code: ErrorCodes.MissingEffect);
        }
    }

    /// <summary>An effect is named bare, as an operation's call names it; a qualified one has no resolution yet.</summary>
    private static IReadOnlyList<Token> Names(FnDecl fn) => [.. fn.Signature.Row?.Effects.Select(entry => entry.Effect is NameExpression named
        ? named.Name
        : throw new DiagnosticException(entry.File, entry.Effect.Span,
            $"a row names each effect by its bare name, and `{entry.File.Slice(entry.Effect.Span)}` is not one",
            "A qualified effect is not delivered yet; write `effect Log`.")) ?? []];
}
