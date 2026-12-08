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
        IReadOnlyList<CkType> types = [.. parameters.Select(parameter => parameter.Type)];
        var pinned = Substitution.Pinned(types);
        RequireMatched(fn, parameters, pinned, sink);
        RequirePinned(fn, types, pinned, sink);
        fn.Signature.Result.Write(phase, result);
        foreach (var (parameter, type) in parameters)
        {
            parameter.Stored.Write(phase, type);
        }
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
            var loose = Substitution.Computed(type).SelectMany(expression => expression.Parameters).FirstOrDefault(each => !pinned.Contains(each));
            if (loose is null)
            {
                continue;
            }

            var written = Writing(parameter.Type, loose);
            throw Refuse.At(sink, written.Span,
                $"the parameter type of `{fn.Name.Text}` writes `{Spans.Text(written.Span)}`, which a call would have to solve for `{loose.Name}` from its argument",
                $"A size is matched only where one value parameter is left, added or subtracted, as `n + 3` against 8; pin `{loose.Name}` by another parameter, as `y: List<T, {loose.Name}>`, or write the size where it is computed, as the result.",
                ErrorCodes.SizeSolved);
        }
    }

    /// <summary>The outermost operation on sizes <paramref name="type"/> writes that names <paramref name="loose"/>.</summary>
    private static HirSizeOperation Writing(HirType type, TypeParameter loose)
    {
        var operations = type.Nodes.OfType<HirSizeOperation>().ToList();
        var inner = operations.SelectMany(operation => new[] { operation.Left, operation.Right }).ToHashSet();
        return operations.Where(operation => !inner.Contains(operation))
            .First(operation => operation.Nodes.OfType<HirNamedType>().Any(named => named.Name.Text == loose.Name));
    }

    /// <summary>
    /// Each type parameter of <paramref name="fn"/> is pinned through one of the types of its parameters,
    /// <paramref name="types"/>, never written at a call: a call pins it from the argument there, <paramref name="pinned"/>.
    /// A side of a union and a function type pin nothing, so one that stands only there is refused too.
    /// </summary>
    private static void RequirePinned(HirFn fn, IReadOnlyList<CkType> types, HashSet<TypeParameter> pinned, ErrorSink sink)
    {
        var indexes = pinned.Select(parameter => parameter.Index).ToHashSet();
        var loose = TypeResolver.PinnedByCall(fn).Where(pair => !indexes.Contains(pair.Index)).FirstOrDefault();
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
