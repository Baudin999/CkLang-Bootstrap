using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// The program's static objects in read-only data, each at its label, aligned as the layout says: the bytes the object
/// holds, run after run, little-endian, and a `.zero` for every byte between runs and after the last. It prints what
/// the lowering decided and decides nothing.
/// </summary>
public static class StaticData
{
    private const int BitsPerByte = 8;

    /// <summary>Every object of <paramref name="statics"/>; nothing when there is none.</summary>
    public static void Emit(AsmWriter writer, IReadOnlyList<IrStatic> statics)
    {
        if (statics.Count == 0)
        {
            return;
        }

        writer.Op(ReadOnlyData);
        foreach (var data in statics)
        {
            writer.Op(Balign, AsmWriter.Number(data.Alignment));
            writer.Label(data.Symbol);
            Bytes(writer, data);
        }
    }

    private static void Bytes(AsmWriter writer, IrStatic data)
    {
        var at = 0;
        foreach (var run in data.Runs)
        {
            Zero(writer, run.Offset - at);
            writer.Op(Directive(run.Format.Bits), AsmWriter.Number(unchecked((long)run.Value)));
            at = run.Offset + (run.Format.Bits / BitsPerByte);
        }

        Zero(writer, data.Size - at);
    }

    private static void Zero(AsmWriter writer, int bytes)
    {
        if (bytes > 0)
        {
            writer.Op(ZeroData, AsmWriter.Number(bytes));
        }
    }

    private static string Directive(int bits) =>
        bits switch
        {
            8 => ByteData,
            16 => ShortData,
            32 => LongData,
            64 => QuadData,
            _ => throw new InvalidOperationException($"compiler bug: a static scalar of {bits} bits"),
        };
}
