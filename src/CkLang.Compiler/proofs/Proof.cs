using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// One claim <see cref="Check"/> makes in <see cref="Function"/> of the source at <see cref="At"/>, and what is known
/// of the value it checks that proves it, or null when it is not proven and the check runs. The check is a
/// <see cref="MirCheckBound"/>, a <see cref="MirCheckFits"/>, or the assignment of a <see cref="MirLeaf"/> that
/// carries its own. <see cref="Reached"/> says whether the facts let any path reach it: a check in a block no edge
/// reaches, or of a value known by none, never runs, so it never fails. <see cref="ProofText"/> words it.
/// </summary>
public sealed record Proof(string Function, SourceId At, MirStatement Check, Known? Fact, bool Reached);
