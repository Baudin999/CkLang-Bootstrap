using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The SSE instructions LIR selects for each step of MIR over floats, emitted into <paramref name="lowering"/>, each at
/// the format of the float it works on: the single-precision instruction for an f32, binary32, and the
/// double-precision one for an f64, binary64. A float lives in a float slot, at a place, or in a constant, and every
/// SSE instruction that reads one takes it from any of the three, but writes a float register, so each step goes
/// through <see cref="Scratch"/>: the float is loaded into it, worked there, and written out. %xmm0 is free for that
/// between calls: a call's float arguments are written into the float argument registers just before it, and its
/// result is read out of %xmm0 just after. A constant is read as the bits of its encoding, which the emitter keeps
/// beside the code.
/// </summary>
public sealed class FloatSelection(FunctionLowering lowering)
{
    /// <summary>The register every float step works in, and the one a float result travels in.</summary>
    public const IrFloatRegister Scratch = IrFloatRegister.Xmm0;

    /// <summary>The register a negation's sign mask is loaded into, beside the float it flips.</summary>
    private const IrFloatRegister Mask = IrFloatRegister.Xmm1;

    /// <summary>The register a rounding to the nearest works out the fraction in, beside the float rounded toward 0.</summary>
    private const IrFloatRegister Fraction = IrFloatRegister.Xmm1;

    /// <summary>The SSE operation of each arithmetic leaf.</summary>
    private static readonly IReadOnlyDictionary<FloorOperation, IrFloatOperation> Arithmetic = new Dictionary<FloorOperation, IrFloatOperation>
    {
        [FloorOperation.FloatAdd] = IrFloatOperation.Add,
        [FloorOperation.FloatSubtract] = IrFloatOperation.Subtract,
        [FloorOperation.FloatMultiply] = IrFloatOperation.Multiply,
        [FloorOperation.FloatDivide] = IrFloatOperation.Divide,
    };

    /// <summary>
    /// The SSE compare of each comparison leaf, and whether it compares its operands the other way round: SSE has
    /// `cmplt` and `cmple`, so `a &gt; b` is `b &lt; a`, which fails on a NaN just as IEEE 754's `a &gt; b` does.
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

    /// <summary>The float slot <paramref name="target"/> takes the float <paramref name="value"/> of <paramref name="format"/>.</summary>
    public void Move(FloatFormat format, IrSlot target, MirOperand value)
    {
        Emit(new IrFloatLoad(format, Scratch, lowering.Word(value)));
        Emit(new IrFloatStore(format, target, Scratch));
    }

    /// <summary>The float slot <paramref name="target"/> takes the float of <paramref name="format"/> stored at <paramref name="from"/>.</summary>
    public void Load(FloatFormat format, IrSlot target, IrPlace from)
    {
        Emit(new IrFloatLoad(format, Scratch, new IrOperand.InPlace(from)));
        Emit(new IrFloatStore(format, target, Scratch));
    }

    /// <summary>The place <paramref name="target"/> takes the float <paramref name="value"/> of <paramref name="format"/>.</summary>
    public void Put(FloatFormat format, IrPlace target, MirOperand value)
    {
        Emit(new IrFloatLoad(format, Scratch, lowering.Word(value)));
        Emit(new IrFloatPut(format, target, Scratch));
    }

    /// <summary>
    /// <paramref name="target"/> takes the answer of <paramref name="number"/>, at the format of its operands: a float
    /// slot the float an arithmetic leaf, a square root or a negation answers, and a Bool slot the 1 or 0 a comparison
    /// answers, the mask its compare leaves and'ed with true.
    /// </summary>
    public void Leaf(MirLocal target, MirFloat number)
    {
        var slot = FunctionLowering.Slot(target);
        var operands = number.Arguments;
        var format = Of(operands[0]);
        if (Arithmetic.TryGetValue(number.Operation, out var operation))
        {
            Emit(new IrFloatLoad(format, Scratch, lowering.Word(operands[0])));
            Emit(new IrFloatLeaf(operation, format, Scratch, lowering.Word(operands[1])));
            Emit(new IrFloatStore(format, slot, Scratch));
        }
        else if (number.Operation == FloorOperation.FloatSquareRoot)
        {
            Emit(new IrFloatLoad(format, Scratch, lowering.Word(operands[0])));
            Emit(new IrFloatUnary(IrFloatUnaryOperation.SquareRoot, format, Scratch));
            Emit(new IrFloatStore(format, slot, Scratch));
        }
        else if (number.Operation == FloorOperation.FloatNegate)
        {
            Emit(new IrFloatLoad(format, Scratch, lowering.Word(operands[0])));
            Emit(new IrFloatLoad(format, Mask, new IrOperand.Constant(unchecked((long)format.SignBit))));
            Emit(new IrFloatNegate(format, Scratch, Mask));
            Emit(new IrFloatStore(format, slot, Scratch));
        }
        else
        {
            Compare(number.Operation, operands[0], operands[1], slot);
            Emit(new IrLeaf(FloorOperation.And, lowering.Format(new MirRead(target)), slot,
                [new IrOperand.InSlot(slot), FunctionLowering.Constant(ConcreteBool.True)], null));
        }
    }

    /// <summary>
    /// The word slot <paramref name="target"/> takes the integer the float operand of <paramref name="leaf"/> rounds to
    /// by its rule. `roundss` and `roundsd` round toward 0, down and up to the integral float, exactly; to the nearest
    /// with a half away from 0 they have no mode, so that rounding takes t, the float toward 0, and adds the float
    /// toward 0 of twice the fraction x - t, which is 1 or -1 exactly where the fraction is a half or more from 0: every
    /// step of it is exact, and a float past 2 to the precision has no fraction. The leaf's claim then holds the
    /// integral float inside its bounds, a NaN and an infinity outside them, and the word it converts to equals it.
    /// </summary>
    public void Round(IrSlot target, MirLeaf leaf)
    {
        var value = leaf.Arguments[0];
        var format = Of(value);
        Emit(new IrFloatLoad(format, Scratch, lowering.Word(value)));
        Emit(new IrFloatUnary(Rounding(leaf.Operation), format, Scratch));
        if (leaf.Operation == FloorOperation.FloatRound)
        {
            Emit(new IrFloatLoad(format, Fraction, lowering.Word(value)));
            Emit(new IrFloatCombine(IrFloatOperation.Subtract, format, Fraction, Scratch));
            Emit(new IrFloatCombine(IrFloatOperation.Add, format, Fraction, Fraction));
            Emit(new IrFloatUnary(IrFloatUnaryOperation.RoundTowardZero, format, Fraction));
            Emit(new IrFloatCombine(IrFloatOperation.Add, format, Scratch, Fraction));
        }

        if (leaf.Fits is { } fits)
        {
            var least = new IrOperand.Constant(unchecked((long)format.Encode(fits.Min)));
            var below = new IrOperand.Constant(unchecked((long)format.Encode(fits.Max + 1)));
            Emit(new IrFloatCheckRange(format, Scratch, least, below, fits.Raises) { Answers = Fitting.Answers(fits) });
        }

        Emit(new IrFloatToWord(format, target, Scratch));
    }

    /// <summary>The rounding to an integral float `roundss` and `roundsd` take first for the leaf <paramref name="operation"/>.</summary>
    private static IrFloatUnaryOperation Rounding(FloorOperation operation) => operation switch
    {
        FloorOperation.FloatTruncate or FloorOperation.FloatRound => IrFloatUnaryOperation.RoundTowardZero,
        FloorOperation.FloatFloor => IrFloatUnaryOperation.RoundDown,
        FloorOperation.FloatCeil => IrFloatUnaryOperation.RoundUp,
        _ => throw new InvalidOperationException($"compiler bug: {operation} rounds no float to an integer"),
    };

    /// <summary>
    /// The word slot <paramref name="mask"/> takes every bit of the operands' format set where the comparison
    /// <paramref name="operation"/> of <paramref name="left"/> and <paramref name="right"/> holds, and none where it
    /// fails, the bits above them clear: what a branch tests against 0.
    /// </summary>
    public void Compare(FloorOperation operation, MirOperand left, MirOperand right, IrSlot mask)
    {
        var (compare, swapped) = Comparisons[operation];
        var (first, second) = swapped ? (right, left) : (left, right);
        var format = Of(left);
        Emit(new IrFloatLoad(format, Scratch, lowering.Word(first)));
        Emit(new IrFloatLeaf(compare, format, Scratch, lowering.Word(second)));
        Emit(new IrFloatBits(format, mask, Scratch));
    }

    /// <summary>
    /// The float slot <paramref name="target"/> takes the float of its format equal to <paramref name="value"/>, as
    /// tomir holds the value a coercion converts: a float of a narrower format, which the machine widens wherever it
    /// lies, or an integer, a constant or the word a local holds. An integer constant is encoded here, exactly; the
    /// machine converts a local's word.
    /// </summary>
    public void Convert(IrSlot target, MirOperand value)
    {
        var format = lowering.Float(target) ?? throw new InvalidOperationException($"compiler bug: a coercion converts into slot {target.Index}, which holds no float");
        Emit(value switch
        {
            _ when lowering.Float(value) is { } from => from == FloatFormat.Binary32 && format == FloatFormat.Binary64
                ? new IrFloatWiden(Scratch, lowering.Word(value))
                : throw new InvalidOperationException($"compiler bug: a coercion converts {from} into {format}, and only binary32 widens into binary64"),
            MirConstant constant => new IrFloatLoad(format, Scratch, new IrOperand.Constant(unchecked((long)format.Encode(constant.Value)))),
            MirRead read => new IrFloatConvert(format, Scratch, FunctionLowering.Slot(read.Local)),
            _ => throw new InvalidOperationException("compiler bug: a coercion converts an integer it holds in no local"),
        });
        Emit(new IrFloatStore(format, target, Scratch));
    }

    /// <summary>
    /// The floats of a call placed as <paramref name="placed"/> says, each written where it travels at its own format:
    /// those on the stack first, through <see cref="Scratch"/>, into the outgoing area, then each into its float
    /// argument register, the first of which is <see cref="Scratch"/>.
    /// </summary>
    public void Pass(CallWords.Placed<MirOperand> placed)
    {
        foreach (var (value, offset) in placed.OnStack)
        {
            if (lowering.Float(value) is { } format)
            {
                Emit(new IrFloatLoad(format, Scratch, lowering.Word(value)));
                Emit(new IrFloatPass(format, offset, Scratch));
            }
        }

        foreach (var (value, register) in placed.InFloatRegisters.Zip(IrRegisters.FloatArguments))
        {
            Emit(new IrFloatLoad(Of(value), register, lowering.Word(value)));
        }
    }

    /// <summary>The float <paramref name="value"/> of <paramref name="format"/> a function returns, written into %xmm0, where its caller reads it.</summary>
    public void Return(FloatFormat format, MirOperand value) => Emit(new IrFloatLoad(format, Scratch, lowering.Word(value)));

    /// <summary>The format of the float <paramref name="value"/> reads, which a step over floats reads alone.</summary>
    private FloatFormat Of(MirOperand value) =>
        lowering.Float(value) ?? throw new InvalidOperationException("compiler bug: a step over floats reads a value that is no float");

    private void Emit(IrInstruction instruction) => lowering.Emit(instruction);
}
