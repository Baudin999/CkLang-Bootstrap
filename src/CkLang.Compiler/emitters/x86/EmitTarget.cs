using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Where one function's code goes: the writer of its assembly, and the operands of its slots, words and places. A slot
/// is the register <paramref name="allocation"/> gives it, or else the image base plus a constant, addressed through
/// %rip: the offset of its slot in the region <paramref name="regions"/> holds for the function it names. A constant
/// word is an immediate when it fits the 32 bits an instruction sign-extends, and otherwise goes through a register. A
/// place with a scaled index is summed into %rdx, with %rcx for each product, so an operand may cost those two.
/// </summary>
public sealed class EmitTarget(AsmWriter writer, IReadOnlyDictionary<string, PlacedRegion> regions, Allocation allocation)
{
    /// <summary>The strides an address scales its index by itself, with no multiply.</summary>
    private static readonly IReadOnlySet<int> AddressScales = new HashSet<int> { 2, 4, 8 };

    public AsmWriter Writer => writer;

    public string Slot(IrSlot slot) => allocation.Register(slot) ?? Image(Offset(slot));

    /// <summary>A constant word's immediate when it fits 32 bits; null for a slot's word or a wider constant.</summary>
    public static string? Immediate(IrOperand word) => word.Match<string?>(_ => null, ImmediateOf);

    /// <summary>
    /// The operand of a word an instruction reads: its slot, or its immediate. A constant wider than 32 bits is
    /// written into <paramref name="scratch"/> first.
    /// </summary>
    public string Operand(IrOperand word, string scratch) =>
        word.Match(Slot, value => ImmediateOf(value) ?? Loaded(value, scratch));

    /// <summary>Writes a word into all 64 bits of <paramref name="register"/>.</summary>
    public void Load(IrOperand word, string register)
    {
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
    /// The operand of a place: a slot itself is its slot's operand, and any other place lies in memory, its address
    /// arithmetic written first when it has a run-time index.
    /// </summary>
    public string Place(IrPlace place)
    {
        if (place.IsSlot)
        {
            return Slot(place.Slot);
        }

        if (place.Scales.Count == 0)
        {
            return Image(Offset(place.Slot) + place.Offset);
        }

        IntoRdx(place);
        return AsmWriter.Memory(0, Rdx);
    }

    /// <summary>
    /// Writes the address of a place into %rdx. An index of stride 1 adds itself, of stride 2, 4 or 8 scales in the
    /// address, and of any other stride is multiplied.
    /// </summary>
    public void IntoRdx(IrPlace place)
    {
        writer.Op(Lea, Image(Offset(place.Slot) + place.Offset), Rdx);
        foreach (var scale in place.Scales)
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

    private int Offset(IrSlot slot) => regions[slot.Function].SlotOffset(slot.Index);

    private static string Image(int offset) => $"{ImageSymbol}+{AsmWriter.Number(offset)}({Rip})";
}
