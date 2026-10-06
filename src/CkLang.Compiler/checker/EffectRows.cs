using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Holds a function's effect row to exactly the effects its body incurs: the effect of each operation it calls, and
/// every effect in the row of each function it calls. A missing effect is refused at the call that incurs it, and an
/// effect the row names but the body never incurs at its name.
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
            foreach (var effect in Incurred(site))
            {
                Require(fn, row, effect, site.Call);
                incurred.Add(effect);
            }
        }

        if (row.FirstOrDefault(named => !incurred.Contains(named.Text)) is { } idle)
        {
            throw new DiagnosticException(fn.File, idle.Span, $"`{fn.Name.Text}` names the effect `{idle.Text}`, but its body never incurs it",
                $"A row names exactly the effects its body incurs; remove `{idle.Text}`.", code: ErrorCodes.IdleEffect);
        }
    }

    private static void Require(FnDecl fn, IReadOnlyList<Token> row, string effect, CallExpression call)
    {
        if (row.All(named => named.Text != effect))
        {
            throw new DiagnosticException(call.File, call.Span,
                $"this call incurs the effect `{effect}`, which the row of `{fn.Name.Text}` does not name",
                $"Name it in the row: `fn {fn.Name.Text}(…) -> … effect {effect}`.", code: ErrorCodes.MissingEffect);
        }
    }

    /// <summary>The effects a call incurs: its operation's effect, or every effect its callee's row names.</summary>
    private static IEnumerable<string> Incurred(CallSite site) =>
        site.Through is { } through ? [through.Effect] : Names(site.Callee).Select(named => named.Text);

    private static IReadOnlyList<Token> Names(FnDecl fn) => [.. fn.Signature.Row?.Effects.Select(effect => effect.Type!.Name) ?? []];
}
