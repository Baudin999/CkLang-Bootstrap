using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// One function with its proven checks removed, the claims its checks make, every word it may return, null when it
/// returns none, each call it makes, what it requires of its callers: each claim it cannot prove whose value it
/// computes from its parameters alone, reading at least one; for a function that answers a Bool, its
/// <see cref="Guard"/>; the term of the word it returns over its parameters, <see cref="Result"/>, or null when it has
/// none; each written arm of an `if` or a `match` that never runs, <see cref="Dead"/>, in source order; and each that a
/// path reaches, <see cref="Live"/>.
/// </summary>
public sealed record ProvenFunction(MirFunction Function, IReadOnlyList<Proof> Proofs, Known? Returns, IReadOnlyList<CallSite> Sites,
    IReadOnlyList<Requirement> Requirements, Implication<int>? Guard, Term? Result, IReadOnlyList<SourceId> Dead, IReadOnlySet<SourceId> Live);
