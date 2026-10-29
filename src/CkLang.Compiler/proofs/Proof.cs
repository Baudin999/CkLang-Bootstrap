using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// One claim <see cref="Check"/>, a <see cref="MirCheckBound"/> or a <see cref="MirCheckFits"/>, makes in
/// <see cref="Function"/> of the source at <see cref="At"/>, and what is known of the value it checks that proves it, or
/// null when it is not proven and the check runs. <see cref="ProofText"/> words it.
/// </summary>
public sealed record Proof(string Function, SourceId At, MirStatement Check, Known? Fact);
