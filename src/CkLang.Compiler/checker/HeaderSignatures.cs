using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Holds the function a module's `.ck` files give a body to the signature its header declares, so the header, the
/// module's public surface, cannot drift from it: the same type parameters, each with the same guard, the same parameter
/// and result types, through the one contract check <see cref="ImplSignatures.Mismatch"/>, the same effects in its row,
/// and the same recursion bound. Each is refused at the body's name.
/// </summary>
public static class HeaderSignatures
{
    private const string Help = "A function takes, answers, uses and recurses exactly as its module's header declares it: write the two signatures alike.";

    /// <summary>
    /// Refuses <paramref name="body"/>, a function of <paramref name="module"/>, into <paramref name="sink"/> when it is
    /// not what <paramref name="signature"/>, its header's, declares, as the steps of <paramref name="phase"/> wrote both.
    /// </summary>
    public static void Require(HirFn signature, HirFn body, string module, HirPhase phase, ErrorSink sink)
    {
        var name = $"{module}::{body.Name.Text}";
        var generics = body.Generics.Read(phase)!;
        var declaredGenerics = signature.Generics.Read(phase)!;
        if (generics.Count != declaredGenerics.Count)
        {
            throw Refuse.At(sink, body.Span, body.Name,
                $"`{name}` takes {generics.Count} type parameters, but its header declares {declaredGenerics.Count}", Help, ErrorCodes.HeaderMismatch);
        }

        foreach (var (parameter, declared) in generics.Zip(declaredGenerics))
        {
            if (!Alike(parameter.Guard, declared.Guard))
            {
                throw Refuse.At(sink, body.Span, body.Name,
                    $"`{name}` guards `{parameter.Name}` {Guarded(parameter.Guard)}, but its header guards it {Guarded(declared.Guard)}", Help,
                    ErrorCodes.HeaderMismatch);
            }
        }

        if (ImplSignatures.Mismatch(signature, body, [], phase) is var (found, wanted))
        {
            throw Refuse.At(sink, body.Span, body.Name, $"`{name}` is `{found}`, but its header declares it as `{wanted}`", Help,
                ErrorCodes.HeaderMismatch);
        }

        var row = Row(body);
        var declaredRow = Row(signature);
        if (!row.SetEquals(declaredRow))
        {
            throw Refuse.At(sink, body.Span, body.Name,
                $"`{name}` names {Effects(row)} in its row, but its header names {Effects(declaredRow)}", Help, ErrorCodes.HeaderMismatch);
        }

        if (Levels(signature, phase) != Levels(body, phase))
        {
            throw Refuse.At(sink, body.Span, body.Name, $"`{name}` is {Recursion(body)}, but its header declares it {Recursion(signature)}", Help,
                ErrorCodes.HeaderMismatch);
        }
    }

    /// <summary>Whether <paramref name="guard"/> and <paramref name="other"/> admit the same types: each holds the other, as a call holds a guard.</summary>
    private static bool Alike(TypeGuard guard, TypeGuard other)
    {
        if (!guard.Holds(other, other.Given([])))
        {
            return false;
        }

        return other.Holds(guard, guard.Given([]));
    }

    private static string Guarded(TypeGuard guard)
    {
        if (guard is NoGuard)
        {
            return "by nothing";
        }

        return $"by `{guard.Written}`";
    }

    /// <summary>The effects the row of <paramref name="fn"/> writes, by name, as <see cref="EffectRows.Written"/> reads them.</summary>
    private static HashSet<string> Row(HirFn fn) => [.. EffectRows.Written(fn).Select(effect => effect.Text)];

    /// <summary>The most levels <paramref name="fn"/> recurses, its step read from its `rec&lt;N&gt;`, or null without one.</summary>
    private static Int128? Levels(HirFn fn, HirPhase phase)
    {
        if (fn.Rec is null)
        {
            return null;
        }

        return fn.Levels.Read(phase);
    }

    private static string Effects(IReadOnlyCollection<string> row)
    {
        if (row.Count == 0)
        {
            return "no effect";
        }

        return string.Join(", ", row.Order(StringComparer.Ordinal).Select(effect => $"`{effect}`"));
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
