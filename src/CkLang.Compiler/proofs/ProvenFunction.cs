using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// One function with its proven checks removed, the claims its checks make, every word it may return, null when it
/// returns none, each call it makes, and what it requires of its callers: each claim it cannot prove whose value it
/// computes from its parameters alone.
/// </summary>
public sealed record ProvenFunction(MirFunction Function, IReadOnlyList<Proof> Proofs, Interval? Returns, IReadOnlyList<CallSite> Sites,
    IReadOnlyList<Requirement> Requirements);
