using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>A local's value is <see cref="From"/>'s value moved by <see cref="By"/>, as <see cref="Offsets"/> keeps it.</summary>
public sealed record Offset(MirLocal From, Int128 By)
{
    /// <summary>
    /// The offset a write of <paramref name="value"/> gives the integer local it writes: of a copy of a local, that
    /// local's value; of a sum of a local and a constant, either way round, or a difference of a local less a constant,
    /// that local's value moved by the constant. Null for any other value, a leaf that wraps among them, and for no
    /// value, as a call writes.
    /// </summary>
    public static Offset? Of(MirRvalue? value)
    {
        if (value is MirUse { Operand: MirRead copied })
        {
            return new(copied.Local, 0);
        }

        if (value is not MirLeaf { Wraps: false } leaf)
        {
            return null;
        }

        var first = leaf.Arguments[0];
        if (leaf.Operation == FloorOperation.Subtract)
        {
            return Moved(first, leaf.Arguments[1], -1);
        }

        if (leaf.Operation != FloorOperation.Add)
        {
            return null;
        }

        return Moved(first, leaf.Arguments[1], 1) ?? Moved(leaf.Arguments[1], first, 1);
    }

    /// <summary>
    /// The offset from the local <paramref name="local"/> reads by <paramref name="sign"/> times the constant
    /// <paramref name="by"/> holds, or null when either operand is not that: one shape, read for both orders of a sum
    /// and for a difference.
    /// </summary>
    private static Offset? Moved(MirOperand local, MirOperand by, int sign)
    {
        if (local is not MirRead read)
        {
            return null;
        }

        if (by is not MirConstant constant)
        {
            return null;
        }

        return new(read.Local, sign * constant.Value);
    }
}
