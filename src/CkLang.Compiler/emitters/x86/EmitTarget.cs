using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Where one function's code goes: the writer of its assembly, and the operands of its slots, words and places. A slot
/// is the register <paramref name="allocation"/> gives it, or else its home in the frame, addressed from %rsp, which
/// the function's prologue set to the frame's base. A narrow scalar in a register is written whole and read through its narrow part, so a read extends exactly
/// what a store to memory would have kept. A constant word is an immediate when it fits the 32 bits an instruction
/// sign-extends, and otherwise goes through a register. A place with a scaled index is summed into %rdx, with %rcx for
/// each product, so an operand may cost those two; its last index, when it lives in a register at a stride an address
/// scales by, stays in the operand.
/// </summary>
public sealed class EmitTarget(AsmWriter writer, Allocation allocation)
{
    /// <summary>The strides an address scales its index by itself, with no multiply.</summary>
    private static readonly IReadOnlySet<int> AddressScales = new HashSet<int> { 1, 2, 4, 8 };

    public AsmWriter Writer => writer;

    public string Slot(IrSlot slot) => allocation.Register(slot) ?? Frame(allocation.Home(slot));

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

    /// <summary>
    /// The operand of a scalar <paramref name="bytes"/> wide at a place. A slot itself is its slot's operand, named by
    /// its part that wide when it lives in a register. Any other place lies in memory, its address arithmetic written
    /// first when it has a run-time index. A last index that lives in a register and scales in the address is read
    /// there, so only the indices before it are summed into %rdx.
    /// </summary>
    public string Place(IrPlace place, int bytes)
    {
        if (place.IsSlot)
        {
            return Register(place.Slot) is { } register ? Registers.Named(register, bytes) : Slot(place.Slot);
        }

        var home = Frame(allocation.Home(place.Slot) + place.Offset);
        if (place.Scales.Count == 0)
        {
            return home;
        }

        var last = place.Scales[^1];
        if (AddressScales.Contains(last.Stride) && allocation.Register(last.Index) is { } index)
        {
            IntoRdx(home, place.Scales.SkipLast(1));
            return AsmWriter.Indexed(Rdx, index, last.Stride);
        }

        IntoRdx(home, place.Scales);
        return AsmWriter.Memory(0, Rdx);
    }

    /// <summary>Writes the address of a place into %rdx.</summary>
    public void IntoRdx(IrPlace place) => IntoRdx(Frame(allocation.Home(place.Slot) + place.Offset), place.Scales);

    /// <summary>
    /// Writes <paramref name="home"/>'s address plus each scaled index into %rdx. An index of stride 1 adds itself, of
    /// stride 2, 4 or 8 scales in the address, and of any other stride is multiplied.
    /// </summary>
    private void IntoRdx(string home, IEnumerable<IrScale> scales)
    {
        writer.Op(Lea, home, Rdx);
        foreach (var scale in scales)
        {
            if (scale.Stride == 1)
            {
                writer.Op(Add, Slot(scale.Index), Rdx);
                continue;
            }

            writer.Op(Mov, Slot(scale.Index), Rcx);
            if (AddressScales.Contains(scale.Stride))
            {
                writer.Op(Lea, AsmWriter.Indexed(Rdx, Rcx, scale.Stride), Rdx);
                continue;
            }

            writer.Op(Imul, AsmWriter.Immediate(scale.Stride), Rcx, Rcx);
            writer.Op(Add, Rcx, Rdx);
        }
    }

    private static string Frame(int offset) => AsmWriter.Memory(offset, Rsp);
}
