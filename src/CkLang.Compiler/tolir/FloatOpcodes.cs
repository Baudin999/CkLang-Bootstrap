using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The SSE instructions over one float format: the scalar single-precision ones over a binary32, and the scalar
/// double-precision ones over a binary64. <see cref="Move"/> moves a float, <see cref="Negate"/> flips its sign bit by
/// a mask, <see cref="FromWord"/> converts a signed word, <see cref="ToWord"/> converts a float to a signed word toward
/// 0, <see cref="Bits"/> moves its bits into a word register of its width, <see cref="SquareRoot"/> takes its square
/// root, <see cref="Round"/> rounds it to an integral float by the mode its immediate names, <see cref="Compare"/>
/// compares two floats into the flags, a NaN unordered, and <see cref="Operations"/> holds each arithmetic operation
/// and compare.
/// </summary>
public sealed record FloatOpcodes(
    IrOpcode Move,
    IrOpcode Negate,
    IrOpcode FromWord,
    IrOpcode ToWord,
    IrOpcode Bits,
    IrOpcode SquareRoot,
    IrOpcode Round,
    IrOpcode Compare,
    IReadOnlyDictionary<IrFloatOperation, IrOpcode> Operations)
{
    private static readonly IReadOnlyDictionary<FloatFormat, FloatOpcodes> Formats = new Dictionary<FloatFormat, FloatOpcodes>
    {
        [FloatFormat.Binary32] = new(IrOpcode.Movss, IrOpcode.Xorps, IrOpcode.Cvtsi2ssq, IrOpcode.Cvttss2si, IrOpcode.Movd, IrOpcode.Sqrtss,
            IrOpcode.Roundss, IrOpcode.Ucomiss, new Dictionary<IrFloatOperation, IrOpcode>
            {
                [IrFloatOperation.Add] = IrOpcode.Addss, [IrFloatOperation.Subtract] = IrOpcode.Subss, [IrFloatOperation.Multiply] = IrOpcode.Mulss,
                [IrFloatOperation.Divide] = IrOpcode.Divss, [IrFloatOperation.CompareEqual] = IrOpcode.Cmpeqss,
                [IrFloatOperation.CompareNotEqual] = IrOpcode.Cmpneqss, [IrFloatOperation.CompareLess] = IrOpcode.Cmpltss,
                [IrFloatOperation.CompareLessOrEqual] = IrOpcode.Cmpless,
            }),
        [FloatFormat.Binary64] = new(IrOpcode.Movsd, IrOpcode.Xorpd, IrOpcode.Cvtsi2sdq, IrOpcode.Cvttsd2si, IrOpcode.Movq, IrOpcode.Sqrtsd,
            IrOpcode.Roundsd, IrOpcode.Ucomisd, new Dictionary<IrFloatOperation, IrOpcode>
            {
                [IrFloatOperation.Add] = IrOpcode.Addsd, [IrFloatOperation.Subtract] = IrOpcode.Subsd, [IrFloatOperation.Multiply] = IrOpcode.Mulsd,
                [IrFloatOperation.Divide] = IrOpcode.Divsd, [IrFloatOperation.CompareEqual] = IrOpcode.Cmpeqsd,
                [IrFloatOperation.CompareNotEqual] = IrOpcode.Cmpneqsd, [IrFloatOperation.CompareLess] = IrOpcode.Cmpltsd,
                [IrFloatOperation.CompareLessOrEqual] = IrOpcode.Cmplesd,
            }),
    };

    /// <summary>
    /// The immediate of `roundss` and `roundsd` that names each rounding to an integral float: 1 down, 2 up, 3 toward
    /// 0, the low two bits of the mode, and bit 2 clear, so the immediate and not the MXCSR picks it.
    /// </summary>
    private static readonly IReadOnlyDictionary<IrFloatUnaryOperation, long> Modes = new Dictionary<IrFloatUnaryOperation, long>
    {
        [IrFloatUnaryOperation.RoundDown] = 1, [IrFloatUnaryOperation.RoundUp] = 2, [IrFloatUnaryOperation.RoundTowardZero] = 3,
    };

    /// <summary>The instructions over <paramref name="format"/>.</summary>
    public static FloatOpcodes Of(FloatFormat format) => Formats[format];

    /// <summary>The immediate that names the rounding <paramref name="operation"/>; any other operation is no rounding.</summary>
    public static long Mode(IrFloatUnaryOperation operation)
    {
        if (!Modes.TryGetValue(operation, out var mode))
        {
            throw new InvalidOperationException($"compiler bug: {operation} is no rounding, and only a rounding takes a mode");
        }

        return mode;
    }
}
