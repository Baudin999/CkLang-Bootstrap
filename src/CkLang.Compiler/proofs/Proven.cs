using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>The program with every proven check removed, and every claim a check made, in each function's source order.</summary>
public sealed record Proven(MirProgram Program, IReadOnlyList<Proof> Proofs);
