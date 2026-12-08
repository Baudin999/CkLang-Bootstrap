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
    /// and a call to it stops with the refusal reported once: its result, its parameters' types and each field of a trait
    /// they read. A type parameter no parameter holds is no refusal here: a call writes it after the function's name, as
    /// `make&lt;Int&gt;(42)`.
    /// </summary>
    public static void Signature(HirFn fn, TypeResolver resolver, HirPhase phase, ErrorSink sink)
    {
        var within = resolver.Within(fn);
        var result = within.ResolveStored(fn.Signature.Returns);
        var parameters = fn.Signature.Parameters.Parameters.Select(parameter => (parameter, Type: within.ResolveParameter(parameter.Type))).ToList();
        var reads = within.Reads(fn.Signature.Parameters.Parameters.Select(parameter => parameter.Type));
        IReadOnlyList<CkType> types = [.. parameters.Select(parameter => parameter.Type)];
        var pinned = Substitution.Pinned(types);
        pinned.UnionWith(reads.Select(read => read.Value).OfType<TypeParameter>());
        RequireMatched(fn, parameters, pinned, sink);
        fn.Signature.Result.Write(phase, result);
        foreach (var (parameter, type) in parameters)
        {
            parameter.Stored.Write(phase, type);
        }

        fn.Reads.Write(phase, reads);
    }

    /// <summary>
    /// Each size expression a parameter of <paramref name="fn"/> writes in its type names only value parameters a call
    /// pins, <paramref name="pinned"/>: through another parameter, as `z: Decimal&lt;a + b&gt;` beside
    /// `x: Decimal&lt;a&gt;, y: Decimal&lt;b&gt;`, or by matching it, as `n` of `xs: List&lt;T, n + 3&gt;`. One left
    /// naming a value parameter no call pins is refused: a call would have to solve it from its argument, and the
    /// checker matches a size but never solves an equation, as `a * b` against 12.
    /// </summary>
    private static void RequireMatched(HirFn fn, IReadOnlyList<(HirValueParameter Parameter, CkType Type)> parameters, HashSet<TypeParameter> pinned,
        ErrorSink sink)
    {
        foreach (var (parameter, type) in parameters)
        {
            foreach (var size in Substitution.Computed(type))
            {
                if (size.Parameters.FirstOrDefault(each => !pinned.Contains(each)) is not { } loose)
                {
                    continue;
                }

                throw Refuse.At(sink, parameter.Type.Span,
                    $"the parameter type `{Spans.Text(parameter.Type.Span)}` of `{fn.Name.Text}` takes the size `{size}`, which a call would have to solve for `{loose.Name}` from its argument",
                    $"A size is matched only where one value parameter is left, added or subtracted, as `n + 3` against 8; pin `{loose.Name}` by another parameter, as `y: List<T, {loose.Name}>`, or write the size where it is computed, as the result.",
                    ErrorCodes.SizeSolved);
            }
        }
    }
}
