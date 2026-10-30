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
