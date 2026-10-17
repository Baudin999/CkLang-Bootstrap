using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Where one function's code goes: the writer of its assembly, and the operands of its slots, words and places. A slot
/// is the register <paramref name="allocation"/> gives it, or else its home in the frame, addressed from %rsp, which
/// the function's prologue set to the frame's base. A constant word is an immediate when it fits the 32 bits an
/// instruction sign-extends, and otherwise goes through a register. A location's index is scaled in the address, from
/// its register or through %rdx, or multiplied into %rdx when its stride is no address scale, and an indirect location's
/// base comes from its register or through %rsi.
/// </summary>
public sealed class EmitTarget(AsmWriter writer, Allocation allocation)
{
    /// <summary>The strides an address scales an index by.</summary>
    private static readonly IReadOnlySet<int> AddressScales = new HashSet<int> { 1, 2, 4, 8 };

    /// <summary>The scratch an indirect location's address goes through when its slot lives in memory.</summary>
    private const string BaseScratch = Rsi;

    /// <summary>The scratch a location's index goes through when its slot lives in memory or its stride is no address scale.</summary>
    private const string IndexScratch = Rdx;

    public AsmWriter Writer => writer;

    public string Slot(IrSlot slot) => allocation.Register(slot) ?? Frame(allocation.Home(slot));

    /// <summary>The memory operand of the scalar at <paramref name="place"/>.</summary>
    public string Place(IrPlace place) => Memory(place.At);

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
            : (allocation.Home(at.Slot) + at.Offset, Rsp);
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
    public string? Register(IrSlot slot) => allocation.Register(slot);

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
    /// <paramref name="read"/>, a word read after the write starts, lives there too. Then it is %rax.
    /// </summary>
    public string Into(IrSlot slot, IrOperand? read = null)
    {
        var register = Register(slot);
        return register is null || (read is { } word && Register(word) == register) ? Rax : register;
    }

    /// <summary>Writes <paramref name="result"/>, a register, into <paramref name="slot"/>, unless it is the slot's own.</summary>
    public void Settle(string result, IrSlot slot)
    {
        var operand = Slot(slot);
        if (result != operand)
        {
            writer.Op(Mov, result, operand);
        }
    }

    /// <summary>A constant word's immediate when it fits 32 bits; null for a slot's word or a wider constant.</summary>
    public static string? Immediate(IrOperand word) => word.Match<string?>(_ => null, ImmediateOf);

    /// <summary>
    /// The operand of a word an instruction reads: its slot, or its immediate. A constant wider than 32 bits is
    /// written into <paramref name="scratch"/> first.
    /// </summary>
    public string Operand(IrOperand word, string scratch) =>
        word.Match(Slot, value => ImmediateOf(value) ?? Loaded(value, scratch));

    /// <summary>Writes a word into all 64 bits of <paramref name="register"/>; a word already there costs nothing.</summary>
    public void Load(IrOperand word, string register)
    {
        if (Register(word) == register)
        {
            return;
        }

        var (mnemonic, source) = word.Match(
            slot => (Mov, Slot(slot)),
            value => (ImmediateOf(value) is null ? Movabs : Mov, AsmWriter.Immediate(value)));
        writer.Op(mnemonic, source, register);
    }

    /// <summary>The immediate of <paramref name="value"/> when it fits 32 bits, else null.</summary>
    private static string? ImmediateOf(long value) =>
        value is >= int.MinValue and <= int.MaxValue ? AsmWriter.Immediate(value) : null;

    /// <summary><paramref name="register"/>, once a constant is written into it.</summary>
    private string Loaded(long value, string register)
    {
        Load(new IrOperand.Constant(value), register);
        return register;
    }

    private static string Frame(int offset) => AsmWriter.Memory(offset, Rsp);
}
