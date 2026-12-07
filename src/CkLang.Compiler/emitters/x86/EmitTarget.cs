using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Where one function's code goes: the writer of its assembly, and the operands of its slots, words, floats and places.
/// A slot is the register the lowering into LIR gave it, or else its home in the frame, addressed from %rsp, which
/// the function's prologue set to the frame's base. A constant word is an immediate when it fits the 32 bits an
/// instruction sign-extends, and otherwise goes through a register; a constant float is read from
/// <paramref name="constants"/>. A location's index is scaled in the address, from its register or through %rdx, or
/// multiplied into %rdx when its stride is no address scale, and an indirect location's base comes from its register
/// or through %rsi.
/// </summary>
public sealed class EmitTarget(AsmWriter writer, IrFunction function, FloatConstants constants)
{
    /// <summary>The strides an address scales an index by.</summary>
    private static readonly IReadOnlySet<int> AddressScales = new HashSet<int> { 1, 2, 4, 8 };

    /// <summary>The scratch an indirect location's address goes through when its slot lives in memory.</summary>
    private static readonly string BaseScratch = Registers.Quad(IrRegisters.AddressBase);

    /// <summary>The scratch a location's index goes through when its slot lives in memory or its stride is no address scale.</summary>
    private static readonly string IndexScratch = Registers.Quad(IrRegisters.AddressIndex);

    public AsmWriter Writer => writer;

    public string Slot(IrSlot slot) => Register(slot) ?? Frame(Home(slot));

    /// <summary>The memory operand of the scalar at <paramref name="place"/>.</summary>
    public string Place(IrPlace place) => Memory(place.At);

    /// <summary>The operand an SSE instruction reads a float from: a float slot's register or home, a constant kept beside the code, or a place.</summary>
    public string Float(IrOperand value) => value.Match(Slot, constants.Operand, Place);

    /// <summary>
    /// The memory operand of <paramref name="at"/>: its slot's home plus its offset, or for an indirect location the
    /// address its slot holds, from the slot's register or through %rsi, plus its offset; then its index, read from its
    /// register or through %rdx, scaled by its stride. A stride an address cannot scale by is multiplied into %rdx, which
    /// the address scales by 1.
    /// </summary>
    public string Memory(IrLocation at)
    {
        var (offset, register) = at.Indirect
            ? (at.Offset, InRegister(new IrOperand.InSlot(at.Slot), BaseScratch))
            : (Home(at.Slot) + at.Offset, Rsp);
        if (at.Index is not { } index)
        {
            return AsmWriter.Memory(offset, register);
        }
        if (AddressScales.Contains(at.Stride))
        {
            return AsmWriter.Indexed(offset, register, InRegister(new IrOperand.InSlot(index), IndexScratch), at.Stride);
        }
        writer.Op(Imul, AsmWriter.Immediate(at.Stride), Slot(index), IndexScratch);
        return AsmWriter.Indexed(offset, register, IndexScratch, 1);
    }

    /// <summary>The register a slot lives in; null for a slot at its home in the frame.</summary>
    public string? Register(IrSlot slot) => function.Frame.Registers.TryGetValue(slot, out var register) ? Registers.Quad(register) : null;

    /// <summary>
    /// The offset of <paramref name="slot"/>'s home from the frame's base, for an operand that addresses it. A slot that
    /// lives in a register has no address, even a passed parameter whose word arrived at its home, so asking for one is
    /// a miscompile and throws.
    /// </summary>
    private int Home(IrSlot slot) => Register(slot) is { } register
        ? throw new InvalidOperationException($"{function.Symbol}#{slot.Index} lives in {register}, so it has no address")
        : function.Frame.Home(slot);

    /// <summary>
    /// The memory operand of the word a parameter passed on the stack arrives in, its home in the incoming area, which
    /// the entry reads into the register it lives in.
    /// </summary>
    public string Arrival(IrSlot slot) => Frame(function.Frame.Home(slot));

    /// <summary>The register a word lives in; null for a word at its home in the frame or a constant.</summary>
    public string? Register(IrOperand word) => word is IrOperand.InSlot read ? Register(read.Slot) : null;

    /// <summary>The register a word lives in, or else <paramref name="scratch"/>, once the word is written into it.</summary>
    public string InRegister(IrOperand word, string scratch)
    {
        if (Register(word) is { } register)
        {
            return register;
        }

        Load(word, scratch);
        return scratch;
    }

    /// <summary>
    /// The register a write to <paramref name="slot"/> computes in: the slot's own, unless the slot lives in memory or
    /// <paramref name="read"/>, a word read after the write starts, lives there too or is at a place addressed through
    /// it. Then it is %rax.
    /// </summary>
    public string Into(IrSlot slot, IrOperand? read = null)
    {
        var register = Register(slot);
        return register is null || (read is { } word && Reads(word).Contains(register)) ? Rax : register;
    }

    /// <summary>The registers reading <paramref name="word"/> reads: the one its slot lives in, or those its place is addressed through.</summary>
    private IEnumerable<string?> Reads(IrOperand word) =>
        word.Match<IEnumerable<string?>>(slot => [Register(slot)], _ => [],
            place => [place.At.Indirect ? Register(place.At.Slot) : null, place.At.Index is { } index ? Register(index) : null]);

    /// <summary>Writes <paramref name="result"/>, a register, into <paramref name="slot"/>, unless it is the slot's own.</summary>
    public void Settle(string result, IrSlot slot)
    {
        var operand = Slot(slot);
        if (result != operand)
        {
            writer.Op(Mov, result, operand);
        }
    }

    /// <summary>
    /// Writes <paramref name="word"/> into the 64 bits at <paramref name="memory"/>: a constant that fits 32 bits as an
    /// immediate, any other word from its register, or through %rax.
    /// </summary>
    public void Store(IrOperand word, string memory)
    {
        if (Immediate(word) is { } immediate)
        {
            writer.Op(Movq, immediate, memory);
            return;
        }

        writer.Op(Mov, InRegister(word, Rax), memory);
    }

    /// <summary>A constant word's immediate when it fits 32 bits; null for a slot's word or a wider constant.</summary>
    public static string? Immediate(IrOperand word) => word.Match<string?>(_ => null, ImmediateOf, _ => null);

    /// <summary>
    /// The operand of a word an instruction reads: its slot, its immediate, or the memory of a place's scalar of 64
    /// bits. A constant wider than 32 bits, or a narrower scalar, which must be extended, is written into
    /// <paramref name="scratch"/> first.
    /// </summary>
    public string Operand(IrOperand word, string scratch) =>
        word.Match(Slot, value => ImmediateOf(value) ?? Loaded(word, scratch),
            place => place.Scalar.Bits == Word.Bits ? Place(place) : Loaded(word, scratch));

    /// <summary>
    /// Writes a word into all 64 bits of <paramref name="register"/>; a word already there costs nothing. A place's scalar
    /// is extended as its format says.
    /// </summary>
    public void Load(IrOperand word, string register)
    {
        if (Register(word) == register)
        {
            return;
        }

        word.Match<Action>(
            slot => () => writer.Op(Mov, Slot(slot), register),
            value => () => writer.Op(ImmediateOf(value) is null ? Movabs : Mov, AsmWriter.Immediate(value), register),
            place => () => Registers.Load(writer, place.Scalar, Place(place), register))();
    }

    /// <summary>The immediate of <paramref name="value"/> when it fits 32 bits, else null.</summary>
    private static string? ImmediateOf(long value) =>
        value is >= int.MinValue and <= int.MaxValue ? AsmWriter.Immediate(value) : null;

    /// <summary><paramref name="register"/>, once <paramref name="word"/> is written into it.</summary>
    private string Loaded(IrOperand word, string register)
    {
        Load(word, register);
        return register;
    }

    private static string Frame(int offset) => AsmWriter.Memory(offset, Rsp);
}
