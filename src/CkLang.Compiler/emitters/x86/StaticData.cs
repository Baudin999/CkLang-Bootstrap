using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// The program's static objects, each at its quoted symbol, aligned as the layout says: the bytes the object holds, run after
/// run, little-endian, and a `.zero` for every byte between runs and after the last. An object nothing writes lies in
/// read-only data, and a mutable one, a field of a mock's state, in writable data. It prints what the lowering decided
/// and decides nothing.
/// </summary>
public static class StaticData
{
    /// <summary>Every object of <paramref name="statics"/>, each in the section it lies in; nothing when there is none.</summary>
    public static void Emit(AsmWriter writer, IReadOnlyList<IrStatic> statics)
    {
        Section(writer, ReadOnlyData, [.. statics.Where(data => !data.Mutable)]);
        Section(writer, WritableData, [.. statics.Where(data => data.Mutable)]);
    }

    /// <summary>The objects <paramref name="statics"/> in <paramref name="section"/>; nothing when there is none.</summary>
    private static void Section(AsmWriter writer, string section, IReadOnlyList<IrStatic> statics)
    {
        if (statics.Count == 0)
        {
            return;
        }

        writer.Op(section);
        foreach (var data in statics)
        {
            writer.Op(Balign, AsmWriter.Number(data.Alignment));
            writer.Label(Quoted(data.Symbol));
            Bytes(writer, data);
        }
    }

    private static void Bytes(AsmWriter writer, IrStatic data)
    {
        var at = 0;
        foreach (var run in data.Runs)
        {
            Zero(writer, run.Offset - at);
            writer.Op(Directive(run.Bytes), AsmWriter.Number(unchecked((long)run.Value)));
            at = run.Offset + run.Bytes;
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

    /// <summary>The directive that writes a scalar of <paramref name="bytes"/> bytes.</summary>
    private static string Directive(int bytes) =>
        bytes switch
        {
            1 => ByteData,
            2 => ShortData,
            4 => LongData,
            Word.Bytes => QuadData,
            _ => throw new InvalidOperationException($"compiler bug: a static scalar of {bytes} bytes"),
        };
}
