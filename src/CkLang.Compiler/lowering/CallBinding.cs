namespace CkLang.Compiler.Lowering;

/// <summary>
/// How one call binds, computed once at the call before its callee runs: each parameter to the caller's place, for a
/// record or a list, which is never copied, or to the caller's value, for a scalar, which is written into the
/// parameter's slot like a `let`; each parameter of type `Fn`, in <see cref="Lambdas"/>, to its lambda; and the
/// result to the caller's destination.
/// </summary>
public sealed record CallBinding(IReadOnlyList<LoweredValue> Parameters, LoweredValue Result, IReadOnlyList<Closure> Lambdas)
{
    private const string KeySeparator = ", ";

    /// <summary>
    /// What a specialization is keyed on: the places of the records and lists it binds, which its code names, so a
    /// shared specialization never writes a place another call site bound, and the lambdas it lowers. A scalar travels
    /// by value and keys nothing.
    /// </summary>
    public string Key =>
        string.Join(KeySeparator, Parameters.Append(Result).Where(bound => !bound.Stored.IsScalar).Select(bound => bound.Place.ToString())
            .Concat(Lambdas.Select(lambda => lambda.Key)));
}
