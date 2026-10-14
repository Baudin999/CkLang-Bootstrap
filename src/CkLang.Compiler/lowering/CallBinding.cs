using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Layout;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// How one call binds, computed once at the call before its callee runs: each parameter to the caller's place, for a
/// record or a list, which is never copied, or to the caller's value, for a scalar, which is written into the
/// parameter's slot like a `let`; each parameter of type `Fn`, in <see cref="Passed"/>, to its lambda or function; and
/// the result to the caller's destination. A generic callee also binds, in <see cref="Types"/>, the concrete type of
/// each of its type parameters.
/// </summary>
public sealed record CallBinding(IReadOnlyList<CkType> Types, IReadOnlyList<LoweredValue> Parameters, LoweredValue.Placed Result,
    IReadOnlyList<FnBinding> Passed)
{
    private const string KeySeparator = ", ";

    /// <summary>
    /// What a specialization is keyed on: the places of the records and lists it binds, which its code names, so a
    /// shared specialization never writes a place another call site bound, and the lambdas and functions it calls. A
    /// scalar travels by value and keys nothing.
    /// </summary>
    public string Key(Layouts layouts) =>
        string.Join(KeySeparator, Parameters.Append(Result)
            .Where(bound => !layouts.IsScalar(bound.Stored))
            .Select(bound => bound.Match(place => place.ToString(), constant => $"{constant}"))
            .Concat(Passed.Select(passed => passed.Key)));
}
