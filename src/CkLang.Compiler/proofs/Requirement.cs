using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What <see cref="Function"/> requires of every call of it: that <see cref="Value"/>, a term over its parameters, lies
/// in the bound of <see cref="Claim"/>, a claim the function cannot prove from its parameters alone. The claim is the
/// function's own when <see cref="Through"/> is null; otherwise it is a callee's, and the function passes its
/// requirement on at the call at <see cref="Through"/>, whose arguments it computes from its own parameters.
/// </summary>
public sealed record Requirement(string Function, Proof Claim, Term Value)
{
    public SourceId? Through { get; init; }
}
