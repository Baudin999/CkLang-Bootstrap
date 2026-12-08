using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Reads a function's declaration before any body: its parameter and result types, written into its signature, so a
/// call may reach a function declared later.
/// </summary>
public static class FunctionDeclarations
{
    /// <summary>
    /// Writes the signature of <paramref name="fn"/> once all of it is read and holds, so a signature refused leaves none,
    /// and a call to it stops with the refusal reported once.
    /// </summary>
    public static void Signature(HirFn fn, TypeResolver resolver, HirPhase phase, ErrorSink sink)
    {
        var within = resolver.Within(fn);
        var result = within.ResolveStored(fn.Signature.Returns);
        var parameters = fn.Signature.Parameters.Parameters.Select(parameter => (parameter, Type: within.ResolveParameter(parameter.Type))).ToList();
        RequireComputed(fn, parameters, sink);
        RequirePinned(fn, [.. parameters.Select(parameter => parameter.Type)], sink);
        fn.Signature.Result.Write(phase, result);
        foreach (var (parameter, type) in parameters)
        {
            parameter.Stored.Write(phase, type);
        }
    }

    /// <summary>
    /// Each sum of value parameters a parameter of <paramref name="fn"/> writes in its type names only value parameters
    /// the other <paramref name="parameters"/> pin, so a call computes it, as `z: Decimal&lt;a + b&gt;` beside
    /// `x: Decimal&lt;a&gt;, y: Decimal&lt;b&gt;`. A sum naming one no parameter pins is refused: a call would have to
    /// solve it from its argument, and a sum is computed, never solved. A call pins nothing through a sum, so the pins
    /// of the parameters are the pins of the others.
    /// </summary>
    private static void RequireComputed(HirFn fn, IReadOnlyList<(HirValueParameter Parameter, CkType Type)> parameters, ErrorSink sink)
    {
        var pinned = parameters.SelectMany(parameter => Substitution.Pinning(parameter.Type)).ToHashSet();
        foreach (var (parameter, type) in parameters)
        {
            foreach (var (sum, computed) in parameter.Type.Nodes.OfType<HirSum>().Zip(Substitution.Sums(type)))
            {
                if (computed.Terms.FirstOrDefault(term => !pinned.Contains(term)) is { } loose)
                {
                    throw Refuse.At(sink, sum.Span,
                        $"the parameter type of `{fn.Name.Text}` writes the sum `{Spans.Text(sum.Span)}`, which a call would have to solve from its argument: no other parameter pins `{loose.Name}`; a sum is computed, never solved",
                        $"Pin `{loose.Name}` by another parameter, as `y: Decimal<{loose.Name}>`, or write the sum where it is computed, as the result `-> Decimal<{Spans.Text(sum.Span)}>`.",
                        ErrorCodes.SumSolved);
                }
            }
        }
    }

    /// <summary>
    /// Each type parameter of <paramref name="fn"/> is pinned through one of the types of its parameters,
    /// <paramref name="types"/>, never written at a call: a call pins it from the argument there. A side of a union and a
    /// function type pin nothing, so one that stands only there is refused too.
    /// </summary>
    private static void RequirePinned(HirFn fn, IReadOnlyList<CkType> types, ErrorSink sink)
    {
        var pinned = types.SelectMany(Substitution.Pinning).Select(parameter => parameter.Index).ToHashSet();
        var loose = TypeResolver.PinnedByCall(fn).Where(pair => !pinned.Contains(pair.Index)).FirstOrDefault();
        if (loose.Parameter is not { } parameter)
        {
            return;
        }

        var name = parameter.Name.Text;
        var help = $"A call never writes a type argument; it pins `{name}` from what it passes. Give a parameter that type, as in `fn {fn.Name.Text}<{name}>(value: {name})`.";
        var reached = types.SelectMany(Substitution.Reaching).Any(each => each.Index == loose.Index);
        if (reached)
        {
            throw Refuse.At(sink, parameter.Span, parameter.Name,
                $"`{name}` stands in the parameters of `{fn.Name.Text}` only inside a union or a function type, and a call pins no type parameter through either",
                help, ErrorCodes.CannotInfer);
        }

        throw Refuse.At(sink, parameter.Span, parameter.Name, $"`{name}` is the type of no parameter of `{fn.Name.Text}`, so no call can pin it", help,
            ErrorCodes.CannotInfer);
    }
}
