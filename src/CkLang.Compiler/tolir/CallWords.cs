using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Where the values of a call travel, in the order MIR lists them: the address a stored result is written at, the
/// parameters, the captures, the level. A word is an integer, a Bool or an address, and a float an f32 or an f64. The
/// first <see cref="IrTarget.ArgumentRegisters"/> words travel in the argument registers, word i in register i, and the
/// first <see cref="IrTarget.FloatArgumentRegisters"/> floats in the float argument registers, float i in %xmm i, each a
/// float of its own width in a register of either. Each value past its registers goes on the stack, in the order MIR
/// lists them, the j-th of them <see cref="Word.Bytes"/> times j bytes from the base of the stack area, a whole
/// word each, an f32 in its low 4 bytes: the caller's outgoing area, at the base of its frame, which is the
/// callee's incoming area. The caller and the callee both ask here, so they never disagree.
/// </summary>
public static class CallWords
{
    /// <summary>
    /// Where each of <paramref name="values"/> travels, a float where <paramref name="floats"/> says so: the words the
    /// argument registers carry, in order, the floats the float argument registers carry, in order, and each value past
    /// its registers with its offset in the stack area.
    /// </summary>
    public static Placed<T> Of<T>(IReadOnlyList<T> values, Func<T, bool> floats)
    {
        var (words, numbers, stack) = (new List<T>(), new List<T>(), new List<(T, int)>());
        foreach (var value in values)
        {
            var (registers, most) = floats(value) ? (numbers, IrTarget.FloatArgumentRegisters) : (words, IrTarget.ArgumentRegisters);
            if (registers.Count < most)
            {
                registers.Add(value);
            }
            else
            {
                stack.Add((value, stack.Count * Word.Bytes));
            }
        }

        return new(words, numbers, stack);
    }

    /// <summary>
    /// The values of one call by where they travel: <see cref="InRegisters"/> in the argument registers,
    /// <see cref="InFloatRegisters"/> in the float argument registers, and <see cref="OnStack"/> in the stack area,
    /// each with its offset there.
    /// </summary>
    public sealed record Placed<T>(IReadOnlyList<T> InRegisters, IReadOnlyList<T> InFloatRegisters, IReadOnlyList<(T Value, int Offset)> OnStack)
    {
        /// <summary>The bytes the values take in the stack area: a word for each past its registers.</summary>
        public int StackBytes => OnStack.Count * Word.Bytes;
    }
}
