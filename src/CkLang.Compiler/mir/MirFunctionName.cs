namespace CkLang.Compiler.Mir;

/// <summary>
/// Where the source declares a function: in a unit of the stdlib or a module of the project, the module's name, the
/// impl it is a method of, counted from 0 in source order across the module's files, or null for a function of the
/// module, and its own name.
/// </summary>
public sealed record MirFunctionName(bool InStdlib, string Module, int? Impl, string Name);
