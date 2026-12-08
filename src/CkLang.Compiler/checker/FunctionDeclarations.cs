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
        var reads = within.Reads(fn);
        IReadOnlyList<CkType> types = [.. parameters.Select(parameter => parameter.Type)];
        var pinned = Substitution.Pinned(types);
        pinned.UnionWith(reads.Select(read => read.Value).OfType<TypeParameter>());
        pinned.UnionWith(Named(fn, phase));
        RequireMatched(fn, parameters, pinned, sink);
        fn.Signature.Result.Write(phase, result);
        foreach (var (parameter, type) in parameters)
        {
            parameter.Stored.Write(phase, type);
        }

        fn.Reads.Write(phase, reads);
    }

    /// <summary>
    /// Refuses each field of a trait a parameter of <paramref name="fn"/> reads of a type that holds no type parameter, as
    /// `bar` of `Box&lt;Bool, bar: b&gt;`, where no impl of the trait holds at that type, as <paramref name="roster"/>
    /// knows once every impl is in it: the type has no such field. A type that holds a type parameter is held at each call.
    /// </summary>
    public static void Implemented(HirFn fn, TraitRoster roster, HirPhase phase, ErrorSink sink)
    {
        foreach (var read in fn.Reads.Read(phase))
        {
            if (Substitution.Holds(read.Of))
            {
                continue;
            }

            if (roster.Field(read.Trait, read.Of, read.Field) is null)
            {
                var trait = read.Trait.Head.Name.Text;
                throw Refuse.At(sink, read.At, $"`{read.Of}` has no impl of `{trait}`, so it has no field `{read.Field.Name.Text}`",
                    $"Read the field of a type that implements `{trait}`, or implement it for `{read.Of}`.", ErrorCodes.FieldOfNoImpl);
            }
        }
    }

    /// <summary>
    /// The type parameters a call of <paramref name="fn"/> may name after its name, as `w` and `h` of
    /// `grid&lt;3, 4&gt;(cells)`: those it declares itself, and none its impl or its trait gives it or its parameters'
    /// types bind.
    /// </summary>
    private static IEnumerable<TypeParameter> Named(HirFn fn, HirPhase phase)
    {
        var own = fn.Signature.Generics?.Parameters.Count ?? 0;
        return fn.Generics.Read(phase)!.Skip(TypeResolver.Taken(fn).Count).Take(own);
    }

    /// <summary>
    /// Each size expression a parameter of <paramref name="fn"/> writes in its type names only value parameters a call
    /// pins, <paramref name="pinned"/>: through another parameter, as `z: Decimal&lt;a + b&gt;` beside
    /// `x: Decimal&lt;a&gt;, y: Decimal&lt;b&gt;`, by matching it, as `n` of `xs: List&lt;T, n + 3&gt;`, or by naming
    /// it after the function's name, as `grid&lt;3, 4&gt;(cells)` names `w` and `h` of `cells: List&lt;Int, w * h&gt;`.
    /// One left naming a value parameter no call pins is refused: a call would have to solve it from its argument, and
    /// the checker matches a size but never solves an equation, as `a * b` against 12.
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
                    $"A size is matched only where one value parameter is left, added or subtracted, as `n + 3` against 8; pin `{loose.Name}` by another parameter, as `y: List<T, {loose.Name}>`, declare it among the function's own for a call to name, or write the size where it is computed, as the result.",
                    ErrorCodes.SizeSolved);
            }
        }
    }
}
