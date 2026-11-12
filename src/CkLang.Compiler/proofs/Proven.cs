using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The program with every proven check removed, every claim a check made, in each function's source order, what each
/// function requires of its callers, and how each call meets each requirement of its callee.
/// </summary>
public sealed record Proven(MirProgram Program, IReadOnlyList<Proof> Proofs, IReadOnlyList<Requirement> Requirements, IReadOnlyList<Meeting> Meetings);
