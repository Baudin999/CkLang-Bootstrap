using System.Buffers.Binary;
using System.Globalization;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The code of one function as its selection writes it, one line at a time, each line carrying the source of the
/// instruction or terminator it is selected from; the code points of its own its selection jumps to, each named by its
/// stem and a number no other one of the function takes, the one owner of the function's local labels; and the
/// read-only data its code reads, each object under a symbol of its own: the bytes a raise logs, and the float
/// constants an SSE instruction reads, since it takes no immediate.
/// </summary>
public sealed class MachineCode(string symbol, SourceId source)
{
    private const string FloatStem = ".Lck_float_";
    private const string HexBits = "x16";

    private readonly List<IrMachine> _lines = [];
    private readonly Dictionary<string, IrStatic> _data = [];
    private SourceId _source = source;
    private int _points;

    public IReadOnlyList<IrMachine> Lines => _lines;

    /// <summary>The read-only data the code reads, each object once, in the order the code first reads it.</summary>
    public IReadOnlyList<IrStatic> Data => [.. _data.Values];

    /// <summary>All 64 bits of <paramref name="register"/>, or the float register whole.</summary>
    public static IrMachineOperand.Register Quad(IrRegister register) => new(register, Word.Bits);

    /// <summary>The low <paramref name="bits"/> of the word register <paramref name="register"/>.</summary>
    public static IrMachineOperand.Register Named(IrRegister register, int bits) => new(register, bits);

    public static IrMachineOperand.Immediate Immediate(long value) => new(value);

    /// <summary>The memory <paramref name="offset"/> bytes from the address <paramref name="register"/> holds.</summary>
    public static IrMachineOperand.Memory At(int offset, IrRegister register) => new(offset, register, null, 1);

    /// <summary>The lines from here on are selected from the instruction, terminator or block of <paramref name="from"/>.</summary>
    public void From(SourceId from) => _source = from;

    public void Op(IrOpcode opcode, params IrMachineOperand[] operands) => Add(new IrMachine.Op(opcode, operands));

    /// <summary>A jump to <paramref name="to"/> when the flags hold <paramref name="when"/>.</summary>
    public void JumpWhen(IrCondition when, IrDestination to) => Add(new IrMachine.Jump(when, to));

    /// <summary>A jump to <paramref name="to"/>, always.</summary>
    public void Jump(IrDestination to) => Add(new IrMachine.Jump(null, to));

    public void Set(IrCondition when, IrMachineOperand into) => Add(new IrMachine.Set(when, into));

    public void Call(string callee) => Add(new IrMachine.Call(callee));

    public void Point(IrLabel label) => Add(new IrMachine.Point(label));

    /// <summary>A code point of the function's own, named <paramref name="stem"/> and a number no other one of it takes.</summary>
    public IrLabel Fresh(string stem) => new(string.Create(CultureInfo.InvariantCulture, $"{stem}_{_points++}"));

    /// <summary>
    /// The bytes of <paramref name="log"/>, read-only data of the function under a symbol of its own, aligned to a byte:
    /// a word at a time, then the tail 4, 2 and 1 bytes at a time, each little-endian.
    /// </summary>
    public IrMachineOperand.Static Log(IrLog log)
    {
        var name = $".L{symbol}_{log.Label.Name}";
        var bytes = log.Bytes.ToArray();
        var runs = new List<IrStaticRun>();
        var at = 0;
        foreach (var bits in Word.Widths)
        {
            var width = bits / Word.ByteBits;
            for (; bytes.Length - at >= width; at += width)
            {
                runs.Add(new IrStaticRun(at, width, Little(bytes.AsSpan(at, width))));
            }
        }

        _data.TryAdd(name, new IrStatic(name, bytes.Length, 1, runs, Mutable: false));
        return new IrMachineOperand.Static(name);
    }

    /// <summary>
    /// The float constant whose encoding is <paramref name="bits"/>, read-only data in a word of its own, aligned to the
    /// word, under a symbol that spells its bits, so every read of one constant reads one word. An instruction over a
    /// binary64 reads the whole word, and one over a binary32 its low 4 bytes, which hold the 32 bits of its encoding,
    /// the word being little-endian.
    /// </summary>
    public IrMachineOperand.Static FloatConstant(long bits)
    {
        var word = unchecked((ulong)bits);
        var name = FloatStem + word.ToString(HexBits, CultureInfo.InvariantCulture);
        _data.TryAdd(name, new IrStatic(name, Word.Bytes, Word.Bytes, [new IrStaticRun(0, Word.Bytes, word)], Mutable: false));
        return new IrMachineOperand.Static(name);
    }

    /// <summary>The unsigned number <paramref name="bytes"/>, at most a word of them, hold, little-endian.</summary>
    private static ulong Little(ReadOnlySpan<byte> bytes)
    {
        Span<byte> word = stackalloc byte[Word.Bytes];
        bytes.CopyTo(word);
        return BinaryPrimitives.ReadUInt64LittleEndian(word);
    }

    private void Add(IrMachine line) => _lines.Add(line with { Source = _source });
}
