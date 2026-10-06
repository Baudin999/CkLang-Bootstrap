namespace CkLang.Compiler.Driver;

/// <summary>An error with no place in a source file: a missing project, a failing assembler or linker.</summary>
public sealed class CompilerException(string message) : Exception(message);
