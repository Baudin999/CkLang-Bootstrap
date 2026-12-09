using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// Code fenced from the scope it is written in, a <see cref="HirLambda"/> or a <see cref="HirLambdaStep"/>: it reads
/// the locals around it and never writes them.
/// </summary>
public interface IHirFenced
{
    /// <summary>
    /// Each local its body reads that is declared outside it, in its function, once and in the order first read. The
    /// resolver writes it.
    /// </summary>
    public Slot<IReadOnlyList<Symbol>> Captures { get; }
}
