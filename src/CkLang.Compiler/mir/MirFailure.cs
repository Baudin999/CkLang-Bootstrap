namespace CkLang.Compiler.Mir;

/// <summary>A failure <see cref="Error"/> of the kernel that a <see cref="MirSystemCall"/> goes on from at <see cref="To"/>.</summary>
public sealed record MirFailure(KernelError Error, MirBlockId To);
