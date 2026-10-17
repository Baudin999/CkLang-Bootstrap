using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// One function with its proven checks removed, the claims its checks make, every word it may return, null when it
/// returns none, and for each of its calls that takes a word, the callee and the values its destination's type holds.
/// </summary>
public sealed record ProvenFunction(MirFunction Function, IReadOnlyList<Proof> Proofs, Interval? Returns,
    IReadOnlyList<(MirFunctionId Callee, Interval Takes)> Calls);
