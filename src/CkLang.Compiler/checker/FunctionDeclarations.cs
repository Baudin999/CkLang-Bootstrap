using CkLang.Compiler.Foundation;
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
        RequireComputed(fn, sink);
        var result = within.ResolveStored(fn.Signature.Returns);
        var parameters = fn.Signature.Parameters.Parameters.Select(parameter => (parameter, Type: within.ResolveParameter(parameter.Type))).ToList();
        RequirePinned(fn, parameters.Select(parameter => parameter.Type), sink);
        fn.Signature.Result.Write(phase, result);
        foreach (var (parameter, type) in parameters)
        {
            parameter.Stored.Write(phase, type);
        }
    }

    /// <summary>
    /// No parameter of <paramref name="fn"/> writes a sum of value parameters in its type, where a call would have to
    /// solve it from the argument: a sum is computed from value parameters the parameters pin, as the result
    /// `Decimal&lt;a + b&gt;` of `fn mul&lt;a: Size, b: Size&gt;(x: Decimal&lt;a&gt;, y: Decimal&lt;b&gt;)`.
    /// </summary>
    private static void RequireComputed(HirFn fn, ErrorSink sink)
    {
        if (fn.Signature.Parameters.Parameters.SelectMany(parameter => HirSum.In(parameter.Type)).FirstOrDefault() is { } sum)
        {
            throw Refuse.At(sink, sum.Span,
                $"the parameter type of `{fn.Name.Text}` writes the sum `{Refuse.Text(sum.Span)}`, which a call would have to solve from its argument; a sum is computed, never solved",
                "Give each parameter a type of value parameters alone, as `Decimal<a>`, and write the sum where it is computed from them, as the result `-> Decimal<a + b>`.",
                ErrorCodes.SumSolved);
        }
    }

    /// <summary>
    /// Each type parameter of <paramref name="fn"/> is reached by one of the types of its parameters, <paramref name="types"/>,
    /// never written at a call: a call pins it from the argument there.
    /// </summary>
    private static void RequirePinned(HirFn fn, IEnumerable<CkType> types, ErrorSink sink)
    {
        var pinned = types.SelectMany(Substitution.Pinning).Select(parameter => parameter.Index).ToHashSet();
        var loose = TypeResolver.PinnedByCall(fn).Where(pair => !pinned.Contains(pair.Index)).Select(pair => pair.Parameter).FirstOrDefault();
        if (loose is not null)
        {
            throw Refuse.At(sink, loose.Span, loose.Name,
                $"`{loose.Name.Text}` is the type of no parameter of `{fn.Name.Text}`, so no call can pin it",
                $"A call never writes a type argument; it pins `{loose.Name.Text}` from what it passes. Give a parameter that type, as in `fn {fn.Name.Text}<{loose.Name.Text}>(value: {loose.Name.Text})`.",
                ErrorCodes.CannotInfer);
        }
    }
}
