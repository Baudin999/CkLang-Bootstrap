using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// A whole program in MIR: its functions, function i being <c>Functions[i]</c>, its roots, each the function a run of
/// its own starts at, which no call reaches, `main` first, the one table of every type its locals and places name, and
/// the static objects its functions address.
/// </summary>
public sealed record MirProgram(IReadOnlyList<MirFunction> Functions, IReadOnlyList<MirFunctionId> Roots, TypeTable Types, IReadOnlyList<MirStatic> Statics)
{
    /// <summary>`main`, the first root.</summary>
    public MirFunctionId Main => Roots[0];
}
