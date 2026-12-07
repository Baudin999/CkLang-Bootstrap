namespace CkLang.Compiler.Ir;

/// <summary>
/// The check a leaf makes on the flag <see cref="Flag"/> its operation leaves set when its answer lies past the word:
/// right after the operation, a set flag goes on at <see cref="Fails"/>.
/// </summary>
public sealed record IrFlagCheck(IrFlag Flag, IrDestination Fails);
