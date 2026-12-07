using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// A whole program in MIR: its functions, function i being <c>Functions[i]</c>, the one the program starts at, and the
/// one table of every type its locals and places name, and the static objects its functions address.
/// </summary>
public sealed record MirProgram(IReadOnlyList<MirFunction> Functions, MirFunctionId Entry, TypeTable Types, IReadOnlyList<MirStatic> Statics);
