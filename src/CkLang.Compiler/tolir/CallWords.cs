using CkLang.Compiler.Ir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Where the words of a call travel, in the order MIR lists them: the address a stored result is written at, the
/// parameters, the captures, the level. The first <see cref="IrTarget.ArgumentRegisters"/> travel in the argument
/// registers, word i in register i. Each word past them goes on the stack, the j-th of them <see cref="IrTarget.StackWord"/>
/// times j bytes from the base of the stack area: the caller's outgoing area, at the base of its frame, which is the
/// callee's incoming area. The caller and the callee both ask here, so they never disagree.
/// </summary>
public static class CallWords
{
    /// <summary>The words of <paramref name="words"/> the argument registers carry, in order.</summary>
    public static IReadOnlyList<T> InRegisters<T>(IReadOnlyList<T> words) => [.. words.Take(IrTarget.ArgumentRegisters)];

    /// <summary>The words of <paramref name="words"/> past the registers, each with its offset in the stack area.</summary>
    public static IReadOnlyList<(T Word, int Offset)> OnStack<T>(IReadOnlyList<T> words) =>
        [.. words.Skip(IrTarget.ArgumentRegisters).Select((word, index) => (word, index * IrTarget.StackWord))];

    /// <summary>The bytes the words of a call of <paramref name="count"/> words take in the stack area: a word for each past the registers.</summary>
    public static int StackBytes(int count) => Math.Max(count - IrTarget.ArgumentRegisters, 0) * IrTarget.StackWord;
}
