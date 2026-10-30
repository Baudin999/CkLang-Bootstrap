using System.Globalization;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// The float constants a program's instructions read, each the bits of its encoding in a quad, kept once in read-only
/// data beside the code: an SSE instruction takes no immediate, so it reads a constant from memory, addressed from
/// %rip. An instruction over a binary64 reads the whole quad, and one over a binary32 its low 4 bytes, which hold the
/// 32 bits of its encoding, the quad being little-endian. A constant's label spells its bits, so two reads of one
/// constant read one quad.
/// </summary>
public sealed class FloatConstants
{
    private const string Stem = ".Lck_float_";
    private const string HexBits = "x16";
    private const int QuadBytes = 8;

    private readonly SortedSet<ulong> _bits = [];

    /// <summary>The memory operand of the constant whose encoding is <paramref name="bits"/>, which is then kept.</summary>
    public string Operand(long bits)
    {
        _bits.Add(unchecked((ulong)bits));
        return $"{Label(unchecked((ulong)bits))}({Rip})";
    }

    /// <summary>Every constant read, each at its label, aligned to its 8 bytes; nothing when none is read.</summary>
    public void Emit(AsmWriter writer)
    {
        if (_bits.Count == 0)
        {
            return;
        }

        writer.Op(ReadOnlyData);
        writer.Op(Balign, AsmWriter.Number(QuadBytes));
        foreach (var bits in _bits)
        {
            writer.Label(Label(bits));
            writer.Op(QuadData, AsmWriter.Number(unchecked((long)bits)));
        }
    }

    private static string Label(ulong bits) => Stem + bits.ToString(HexBits, CultureInfo.InvariantCulture);
}
