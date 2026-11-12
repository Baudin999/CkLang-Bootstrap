namespace CkLang.Compiler.Proofs;

/// <summary>
/// What <see cref="Function"/> requires of every call of it: that <see cref="Value"/>, a term over its parameters, lies
/// in the bound of <see cref="Claim"/>, a claim the function cannot prove from its parameters alone. The claim is the
/// function's own, or a callee's that it passes on, whose arguments it computes from its own parameters: then it holds
/// one requirement for each shape of term its calls pass on, whatever the number of calls.
/// </summary>
public sealed record Requirement(string Function, Proof Claim, Term Value);
