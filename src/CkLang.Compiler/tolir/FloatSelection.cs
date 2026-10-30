using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The SSE2 instructions LIR selects for each step of MIR over floats, emitted into <paramref name="lowering"/>. A
/// float lives in a float slot, at a place, or in a constant, and every SSE2 instruction that reads one takes it from
/// any of the three, but writes a float register, so each step goes through <see cref="Scratch"/>: the float is loaded
/// into it, worked there, and written out. %xmm0 is free for that between calls: a call's float arguments are written
/// into the float argument registers just before it, and its result is read out of %xmm0 just after. A constant is read
/// as the bits of its encoding, which the emitter keeps beside the code.
/// </summary>
public sealed class FloatSelection(FunctionLowering lowering)
{
    /// <summary>The register every float step works in, and the one a float result travels in.</summary>
    public const IrFloatRegister Scratch = IrFloatRegister.Xmm0;

    /// <summary>The register a negation's sign mask is loaded into, beside the float it flips.</summary>
    private const IrFloatRegister Mask = IrFloatRegister.Xmm1;

    /// <summary>The IEEE 754 sign bit of a binary64, the one bit a negation flips: the encoding of -0, which sets it alone.</summary>
    private static readonly long SignBit = BitConverter.DoubleToInt64Bits(-0.0);

    /// <summary>The SSE2 operation of each arithmetic leaf.</summary>
    private static readonly IReadOnlyDictionary<FloorOperation, IrFloatOperation> Arithmetic = new Dictionary<FloorOperation, IrFloatOperation>
    {
        [FloorOperation.FloatAdd] = IrFloatOperation.Add,
        [FloorOperation.FloatSubtract] = IrFloatOperation.Subtract,
        [FloorOperation.FloatMultiply] = IrFloatOperation.Multiply,
        [FloorOperation.FloatDivide] = IrFloatOperation.Divide,
    };

    /// <summary>
    /// The SSE2 compare of each comparison leaf, and whether it compares its operands the other way round: SSE2 has
    /// `cmpltsd` and `cmplesd`, so `a &gt; b` is `b &lt; a`, which fails on a NaN just as IEEE 754's `a &gt; b` does.
    /// </summary>
    private static readonly IReadOnlyDictionary<FloorOperation, (IrFloatOperation Compare, bool Swapped)> Comparisons =
        new Dictionary<FloorOperation, (IrFloatOperation, bool)>
        {
            [FloorOperation.FloatEqual] = (IrFloatOperation.CompareEqual, false),
            [FloorOperation.FloatNotEqual] = (IrFloatOperation.CompareNotEqual, false),
            [FloorOperation.FloatLess] = (IrFloatOperation.CompareLess, false),
            [FloorOperation.FloatLessOrEqual] = (IrFloatOperation.CompareLessOrEqual, false),
            [FloorOperation.FloatGreater] = (IrFloatOperation.CompareLess, true),
            [FloorOperation.FloatGreaterOrEqual] = (IrFloatOperation.CompareLessOrEqual, true),
        };

    /// <summary>The float slot <paramref name="target"/> takes the float <paramref name="value"/>.</summary>
    public void Move(IrSlot target, MirOperand value)
    {
        Emit(new IrFloatLoad(Scratch, lowering.Word(value)));
        Emit(new IrFloatStore(target, Scratch));
    }

    /// <summary>The float slot <paramref name="target"/> takes the float stored at <paramref name="from"/>.</summary>
    public void Load(IrSlot target, IrPlace from)
    {
        Emit(new IrFloatLoad(Scratch, new IrOperand.InPlace(from)));
        Emit(new IrFloatStore(target, Scratch));
    }

    /// <summary>The place <paramref name="target"/> takes the float <paramref name="value"/>.</summary>
    public void Put(IrPlace target, MirOperand value)
    {
        Emit(new IrFloatLoad(Scratch, lowering.Word(value)));
        Emit(new IrFloatPut(target, Scratch));
    }

    /// <summary>
    /// <paramref name="target"/> takes the answer of <paramref name="number"/>: a float slot the float an arithmetic
    /// leaf or a negation answers, and a Bool slot the 1 or 0 a comparison answers, the mask its compare leaves and'ed
    /// with true.
    /// </summary>
    public void Leaf(MirLocal target, MirFloat number)
    {
        var slot = FunctionLowering.Slot(target);
        var operands = number.Arguments;
        if (Arithmetic.TryGetValue(number.Operation, out var operation))
        {
            Emit(new IrFloatLoad(Scratch, lowering.Word(operands[0])));
            Emit(new IrFloatLeaf(operation, Scratch, lowering.Word(operands[1])));
            Emit(new IrFloatStore(slot, Scratch));
        }
        else if (number.Operation == FloorOperation.FloatNegate)
        {
            Emit(new IrFloatLoad(Scratch, lowering.Word(operands[0])));
            Emit(new IrFloatLoad(Mask, new IrOperand.Constant(SignBit)));
            Emit(new IrFloatNegate(Scratch, Mask));
            Emit(new IrFloatStore(slot, Scratch));
        }
        else
        {
            Compare(number.Operation, operands[0], operands[1], slot);
            Emit(new IrLeaf(FloorOperation.And, lowering.Format(new MirRead(target)), slot,
                [new IrOperand.InSlot(slot), FunctionLowering.Constant(ConcreteBool.True)], null));
        }
    }

    /// <summary>
    /// The word slot <paramref name="mask"/> takes all 64 bits set where the comparison <paramref name="operation"/> of
    /// <paramref name="left"/> and <paramref name="right"/> holds, and none where it fails: what a branch tests against
    /// 0.
    /// </summary>
    public void Compare(FloorOperation operation, MirOperand left, MirOperand right, IrSlot mask)
    {
        var (compare, swapped) = Comparisons[operation];
        var (first, second) = swapped ? (right, left) : (left, right);
        Emit(new IrFloatLoad(Scratch, lowering.Word(first)));
        Emit(new IrFloatLeaf(compare, Scratch, lowering.Word(second)));
        Emit(new IrFloatBits(mask, Scratch));
    }

    /// <summary>
    /// The float slot <paramref name="target"/> takes the float equal to <paramref name="integer"/>, a constant or the
    /// word a local holds, as tomir holds the value a coercion converts. A constant is converted here, exactly; the
    /// machine converts a local's word.
    /// </summary>
    public void Convert(IrSlot target, MirOperand integer)
    {
        Emit(integer switch
        {
            MirConstant constant => new IrFloatLoad(Scratch, new IrOperand.Constant(BitConverter.DoubleToInt64Bits((double)constant.Value))),
            MirRead read => new IrFloatConvert(Scratch, FunctionLowering.Slot(read.Local)),
            _ => throw new InvalidOperationException("compiler bug: a coercion converts an integer it holds in no local"),
        });
        Emit(new IrFloatStore(target, Scratch));
    }

    /// <summary>
    /// The floats of a call placed as <paramref name="placed"/> says, each written where it travels: those on the stack
    /// first, through <see cref="Scratch"/>, into the outgoing area, then each into its float argument register, the
    /// first of which is <see cref="Scratch"/>.
    /// </summary>
    public void Pass(CallWords.Placed<MirOperand> placed)
    {
        foreach (var (value, offset) in placed.OnStack.Where(passed => lowering.Float(passed.Value)))
        {
            Emit(new IrFloatLoad(Scratch, lowering.Word(value)));
            Emit(new IrFloatPass(offset, Scratch));
        }

        foreach (var (value, register) in placed.InFloatRegisters.Zip(IrRegisters.FloatArguments))
        {
            Emit(new IrFloatLoad(register, lowering.Word(value)));
        }
    }

    /// <summary>The float a function returns, written into %xmm0, where its caller reads it.</summary>
    public void Return(MirOperand value) => Emit(new IrFloatLoad(Scratch, lowering.Word(value)));

    private void Emit(IrInstruction instruction) => lowering.Emit(instruction);
}
