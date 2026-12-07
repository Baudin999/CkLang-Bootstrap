using System.Buffers.Binary;
using System.Globalization;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The read-only data the code of the function <paramref name="symbol"/> reads, each object under a symbol of its own:
/// the bytes a raise logs, and the float constants an SSE instruction reads, since it takes no immediate.
/// </summary>
public sealed class ReadOnlyData(string symbol)
{
    private const string FloatStem = ".Lck_float_";
    private const string HexBits = "x16";

    private readonly Dictionary<string, IrStatic> _objects = [];

    /// <summary>Each object the code reads, once, in the order the code first reads it.</summary>
    public IReadOnlyList<IrStatic> Objects => [.. _objects.Values];

    /// <summary>
    /// The bytes of <paramref name="log"/>, under a symbol of the function's own, aligned to a byte and written in the
    /// runs <see cref="Word.Runs"/> splits them into, each little-endian.
    /// </summary>
    public IrMachineOperand.Static Log(IrLog log)
    {
        var name = $".L{symbol}_{log.Label.Name}";
        var bytes = log.Bytes.ToArray();
        var runs = new List<IrStaticRun>();
        foreach (var (offset, bits) in Word.Runs(bytes.Length))
        {
            var width = bits / Word.ByteBits;
            runs.Add(new IrStaticRun(offset, width, Little(bytes.AsSpan(offset, width))));
        }

        _objects.TryAdd(name, new IrStatic(name, bytes.Length, 1, runs, Mutable: false));
        return new IrMachineOperand.Static(name);
    }

    /// <summary>
    /// The float constant whose encoding is <paramref name="bits"/>, in a word of its own, aligned to the word, under a
    /// symbol that spells its bits, so every read of one constant reads one word. An instruction over a binary64 reads
    /// the whole word, and one over a binary32 its low 4 bytes, which hold the 32 bits of its encoding, the word being
    /// little-endian.
    /// </summary>
    public IrMachineOperand.Static FloatConstant(long bits)
    {
        var word = unchecked((ulong)bits);
        var name = FloatStem + word.ToString(HexBits, CultureInfo.InvariantCulture);
        _objects.TryAdd(name, new IrStatic(name, Word.Bytes, Word.Bytes, [new IrStaticRun(0, Word.Bytes, word)], Mutable: false));
        return new IrMachineOperand.Static(name);
    }

    /// <summary>The unsigned number <paramref name="bytes"/>, at most a word of them, hold, little-endian.</summary>
    private static ulong Little(ReadOnlySpan<byte> bytes)
    {
        Span<byte> word = stackalloc byte[Word.Bytes];
        bytes.CopyTo(word);
        return BinaryPrimitives.ReadUInt64LittleEndian(word);
    }
}
