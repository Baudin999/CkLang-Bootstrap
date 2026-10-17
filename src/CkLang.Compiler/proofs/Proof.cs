using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// One claim a check makes in <see cref="Function"/>, of the source at <see cref="At"/>: <see cref="Claim"/>, and the
/// fact that proves it, or null when it is not proven and its check runs.
/// </summary>
public sealed record Proof(string Function, MirSource At, string Claim, string? Fact);
