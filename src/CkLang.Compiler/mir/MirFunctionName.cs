namespace CkLang.Compiler.Mir;

/// <summary>
/// Where the source declares a function: in a unit of the stdlib or a module of the project, the module's name, the
/// impl it is a method of, counted from 0 in source order across the module's files, or null for a function of the
/// module, and its own name. An instance of a function with type parameters is counted from 0 among its declaration's
/// instances in <see cref="Instance"/>, null for a function without them.
/// </summary>
public sealed record MirFunctionName(bool InStdlib, string Module, int? Impl, string Name)
{
    public int? Instance { get; init; }
}
