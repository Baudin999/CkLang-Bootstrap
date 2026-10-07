using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Where one function's code goes: the writer of its assembly, and the operands of its slots and places. A slot is the
/// image base plus a constant, addressed through %rip: the offset of its slot in the region <paramref name="regions"/>
/// holds for the function it names. A place with a scaled index is summed into %rdx, with %rcx for each product, so an
/// operand may cost those two.
/// </summary>
public sealed class EmitTarget(AsmWriter writer, IReadOnlyDictionary<string, PlacedRegion> regions)
{
    public AsmWriter Writer => writer;

    public string Slot(IrSlot slot) => Image(Offset(slot));

    /// <summary>The operand of a place, writing the address arithmetic first when it has a run-time index.</summary>
    public string Place(IrPlace place)
    {
        if (place.Scales.Count == 0)
        {
            return Image(Offset(place.Slot) + place.Offset);
        }

        IntoRdx(place);
        return AsmWriter.Memory(0, Rdx);
    }

    /// <summary>Writes the address of a place into %rdx.</summary>
    public void IntoRdx(IrPlace place)
    {
        writer.Op(Lea, Image(Offset(place.Slot) + place.Offset), Rdx);
        foreach (var scale in place.Scales)
        {
            writer.Op(Mov, Slot(scale.Index), Rcx);
            writer.Op(Imul, AsmWriter.Immediate(scale.Stride), Rcx, Rcx);
            writer.Op(Add, Rcx, Rdx);
        }
    }

    private int Offset(IrSlot slot) => regions[slot.Function].SlotOffset(slot.Index);

    private static string Image(int offset) => $"{ImageSymbol}+{AsmWriter.Number(offset)}({Rip})";
}
