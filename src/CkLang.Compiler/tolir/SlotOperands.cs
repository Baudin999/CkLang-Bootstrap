using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.ToLir.MachineCode;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The operands of one function's slots, words, floats and places, once every slot has its register or its home, and
/// the lines that bring a word into a register or a slot. A slot is the register the allocation gave it, or else its
/// home in the frame, addressed from %rsp, which the function's entry set to the frame's base. A constant word is an
/// immediate when it fits the 32 bits an instruction sign-extends, and otherwise goes through a register; a constant
/// float is read from beside the code. A location's index is scaled in the address, from its register or through
/// <see cref="AddressIndex"/>, or multiplied into it when its stride is no address scale, and an indirect location's
/// base comes from its register or through <see cref="AddressBase"/>.
/// </summary>
public sealed class SlotOperands(MachineCode code, IrFrame frame)
{
    /// <summary>
    /// The register an indirect location's address goes through when the slot that holds it lives in memory: no slot
    /// lives in it, and an argument of a call that reads a place is read before the call's own registers are written.
    /// </summary>
    public const IrRegister AddressBase = IrRegister.Rsi;

    /// <summary>
    /// The register a location's index goes through when its slot lives in memory or its stride is no scale an address
    /// takes, which the index is then multiplied by into it. No slot lives in it.
    /// </summary>
    public const IrRegister AddressIndex = IrRegister.Rdx;

    /// <summary>The strides an address scales an index by.</summary>
    private static readonly IReadOnlySet<int> AddressScales = new HashSet<int> { 1, 2, 4, 8 };

    /// <summary>
    /// The instruction that loads a scalar of each format into a register, and the width of the register it names. A
    /// load extends to 64 bits: a signed scalar by its sign, an unsigned one with zeroes, which a 32-bit `movl` does by
    /// itself.
    /// </summary>
    private static readonly IReadOnlyDictionary<IntegerFormat, (IrOpcode Opcode, int Into)> Loads =
        new Dictionary<IntegerFormat, (IrOpcode Opcode, int Into)>
        {
            [new(Word.Bits, true)] = (IrOpcode.Movq, Word.Bits),
            [new(Word.Bits, false)] = (IrOpcode.Movq, Word.Bits),
            [new(IrTarget.LongBits, true)] = (IrOpcode.Movslq, Word.Bits),
            [new(IrTarget.LongBits, false)] = (IrOpcode.Movl, IrTarget.LongBits),
            [new(IrTarget.ShortBits, true)] = (IrOpcode.Movswq, Word.Bits),
            [new(IrTarget.ShortBits, false)] = (IrOpcode.Movzwq, Word.Bits),
            [new(Word.ByteBits, true)] = (IrOpcode.Movsbq, Word.Bits),
            [new(Word.ByteBits, false)] = (IrOpcode.Movzbq, Word.Bits),
        };

    public IrMachineOperand Slot(IrSlot slot)
    {
        if (Register(slot) is { } register)
        {
            return Quad(register);
        }

        return At(Home(slot), IrRegister.Rsp);
    }

    /// <summary>The memory of the scalar at <paramref name="place"/>.</summary>
    public IrMachineOperand.Memory Place(IrPlace place) => Memory(place.At);

    /// <summary>The operand an SSE instruction reads a float from: a float slot's register or home, a constant kept beside the code, or a place.</summary>
    public IrMachineOperand Float(IrOperand value) => value.Match(Slot, bits => new IrMachineOperand.FloatConstant(bits), Place);

    /// <summary>
    /// The memory of <paramref name="at"/>: its slot's home plus its offset, or for an indirect location the address its
    /// slot holds, from the slot's register or through <see cref="AddressBase"/>, plus its offset; then its index, read
    /// from its register or through <see cref="AddressIndex"/>, scaled by its stride. A stride an address cannot scale by
    /// is multiplied into <see cref="AddressIndex"/>, which the address scales by 1.
    /// </summary>
    public IrMachineOperand.Memory Memory(IrLocation at)
    {
        var offset = at.Offset;
        var register = IrRegister.Rsp;
        if (at.Indirect)
        {
            register = InRegister(new IrOperand.InSlot(at.Slot), AddressBase);
        }
        else
        {
            offset += Home(at.Slot);
        }

        if (at.Index is not { } index)
        {
            return At(offset, register);
        }

        if (AddressScales.Contains(at.Stride))
        {
            return new IrMachineOperand.Memory(offset, register, InRegister(new IrOperand.InSlot(index), AddressIndex), at.Stride);
        }

        code.Op(IrOpcode.Imul, Immediate(at.Stride), Slot(index), Quad(AddressIndex));
        return new IrMachineOperand.Memory(offset, register, AddressIndex, 1);
    }

    /// <summary>The register a slot lives in; null for a slot at its home in the frame.</summary>
    public IrRegister? Register(IrSlot slot)
    {
        if (frame.Registers.TryGetValue(slot, out var register))
        {
            return register;
        }

        return null;
    }

    /// <summary>
    /// The offset of <paramref name="slot"/>'s home from the frame's base, for an operand that addresses it. A slot that
    /// lives in a register has no address, even a passed parameter whose word arrived at its home, so asking for one is
    /// a miscompile and throws.
    /// </summary>
    private int Home(IrSlot slot)
    {
        if (Register(slot) is { } register)
        {
            throw new InvalidOperationException($"slot {slot.Index} lives in {register}, so it has no address");
        }

        return frame.Home(slot);
    }

    /// <summary>
    /// The memory of the word a parameter passed on the stack arrives in, its home in the incoming area, which the entry
    /// reads into the register it lives in.
    /// </summary>
    public IrMachineOperand Arrival(IrSlot slot) => At(frame.Home(slot), IrRegister.Rsp);

    /// <summary>The register a word lives in; null for a word at its home in the frame, a constant or a place's scalar.</summary>
    public IrRegister? Register(IrOperand word)
    {
        if (word is IrOperand.InSlot read)
        {
            return Register(read.Slot);
        }

        return null;
    }

    /// <summary>The register a word lives in, or else <paramref name="scratch"/>, once the word is written into it.</summary>
    public IrRegister InRegister(IrOperand word, IrRegister scratch)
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
    /// it. Then it is %rax, which no slot takes.
    /// </summary>
    public IrRegister Into(IrSlot slot, IrOperand? read = null)
    {
        if (Register(slot) is not { } register)
        {
            return IrRegister.Rax;
        }

        if (read is { } word && Reads(word).Contains(register))
        {
            return IrRegister.Rax;
        }

        return register;
    }

    /// <summary>The registers reading <paramref name="word"/> reads: the one its slot lives in, or those its place is addressed through.</summary>
    private IReadOnlyList<IrRegister?> Reads(IrOperand word) =>
        word.Match<IReadOnlyList<IrRegister?>>(slot => [Register(slot)], _ => [], place => Addressed(place.At));

    /// <summary>The registers <paramref name="at"/> is addressed through: its slot's when it is indirect, and its index's.</summary>
    private IReadOnlyList<IrRegister?> Addressed(IrLocation at)
    {
        IrRegister? register = null;
        if (at.Indirect)
        {
            register = Register(at.Slot);
        }

        IrRegister? index = null;
        if (at.Index is { } slot)
        {
            index = Register(slot);
        }

        return [register, index];
    }

    /// <summary>Writes <paramref name="result"/>, a register, into <paramref name="slot"/>, unless it is the slot's own.</summary>
    public void Settle(IrRegister result, IrSlot slot)
    {
        var operand = Slot(slot);
        if (operand != Quad(result))
        {
            code.Op(IrOpcode.Mov, Quad(result), operand);
        }
    }

    /// <summary>
    /// Writes <paramref name="word"/> into the 64 bits at <paramref name="memory"/>: a constant that fits 32 bits as an
    /// immediate, any other word from its register, or through %rax.
    /// </summary>
    public void Store(IrOperand word, IrMachineOperand memory)
    {
        if (ImmediateOf(word) is { } immediate)
        {
            code.Op(IrOpcode.Movq, immediate, memory);
            return;
        }

        code.Op(IrOpcode.Mov, Quad(InRegister(word, IrRegister.Rax)), memory);
    }

    /// <summary>A constant word's immediate when it fits 32 bits; null for a slot's word, a place's scalar or a wider constant.</summary>
    public static IrMachineOperand.Immediate? ImmediateOf(IrOperand word) => word.Match<IrMachineOperand.Immediate?>(_ => null, ImmediateOf, _ => null);

    /// <summary>
    /// The operand of a word an instruction reads: its slot, its immediate, or the memory of a place's scalar of 64
    /// bits. A constant wider than 32 bits, or a narrower scalar, which must be extended, is written into
    /// <paramref name="scratch"/> first.
    /// </summary>
    public IrMachineOperand Operand(IrOperand word, IrRegister scratch) =>
        word.Match(Slot, value => ImmediateOf(value) ?? Loaded(word, scratch), place => Scalar(place, word, scratch));

    /// <summary>The memory of a place's scalar of 64 bits; a narrower one, which must be extended, is written into <paramref name="scratch"/> first.</summary>
    private IrMachineOperand Scalar(IrPlace place, IrOperand word, IrRegister scratch)
    {
        if (place.Scalar.Bits == Word.Bits)
        {
            return Place(place);
        }

        return Loaded(word, scratch);
    }

    /// <summary>
    /// Writes a word into all 64 bits of <paramref name="register"/>; a word already there costs nothing. A constant
    /// past 32 bits takes `movabs`, and a place's scalar is extended as its format says.
    /// </summary>
    public void Load(IrOperand word, IrRegister register)
    {
        if (Register(word) == register)
        {
            return;
        }

        if (word is IrOperand.InSlot read)
        {
            code.Op(IrOpcode.Mov, Slot(read.Slot), Quad(register));
            return;
        }

        if (word is IrOperand.Constant constant)
        {
            LoadConstant(constant.Bits, register);
            return;
        }

        var place = ((IrOperand.InPlace)word).Place;
        Load(place.Scalar, Place(place), register);
    }

    private void LoadConstant(long value, IrRegister register)
    {
        if (ImmediateOf(value) is { } immediate)
        {
            code.Op(IrOpcode.Mov, immediate, Quad(register));
            return;
        }

        code.Op(IrOpcode.Movabs, Immediate(value), Quad(register));
    }

    /// <summary>Loads the scalar of <paramref name="format"/> at <paramref name="memory"/> into all 64 bits of <paramref name="register"/>.</summary>
    public void Load(IntegerFormat format, IrMachineOperand memory, IrRegister register)
    {
        var (opcode, into) = Loads[format];
        code.Op(opcode, memory, Named(register, into));
    }

    /// <summary>The immediate of <paramref name="value"/> when it fits 32 bits, else null.</summary>
    private static IrMachineOperand.Immediate? ImmediateOf(long value)
    {
        if (value is >= int.MinValue and <= int.MaxValue)
        {
            return Immediate(value);
        }

        return null;
    }

    /// <summary><paramref name="register"/>, once <paramref name="word"/> is written into it.</summary>
    private IrMachineOperand Loaded(IrOperand word, IrRegister register)
    {
        Load(word, register);
        return Quad(register);
    }
}
