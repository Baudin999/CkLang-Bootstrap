using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// The SSE instructions over one float format, each the one an instruction of LIR names at that format: the scalar
/// single-precision ones over a binary32, and the scalar double-precision ones over a binary64. <see cref="Move"/>
/// moves a float, <see cref="Negate"/> flips its sign bit by a mask, <see cref="FromWord"/> converts a signed word,
/// <see cref="ToWord"/> converts a float to a signed word toward 0, <see cref="Bits"/> moves its bits into a word
/// register of its width, <see cref="SquareRoot"/> takes its square root, <see cref="Round"/> rounds it to an integral
/// float by the mode its immediate names, <see cref="Compare"/> compares two floats into the flags, a NaN unordered,
/// and <see cref="Operations"/> holds each arithmetic operation and compare.
/// </summary>
public sealed record FloatInstructions(
    string Move,
    string Negate,
    string FromWord,
    string ToWord,
    string Bits,
    string SquareRoot,
    string Round,
    string Compare,
    IReadOnlyDictionary<IrFloatOperation, string> Operations)
{
    private static readonly IReadOnlyDictionary<FloatFormat, FloatInstructions> Formats = new Dictionary<FloatFormat, FloatInstructions>
    {
        [FloatFormat.Binary32] = new(Movss, Xorps, Cvtsi2ssq, Cvttss2si, Movd, Sqrtss, Roundss, Ucomiss, new Dictionary<IrFloatOperation, string>
        {
            [IrFloatOperation.Add] = Addss, [IrFloatOperation.Subtract] = Subss, [IrFloatOperation.Multiply] = Mulss,
            [IrFloatOperation.Divide] = Divss, [IrFloatOperation.CompareEqual] = Cmpeqss, [IrFloatOperation.CompareNotEqual] = Cmpneqss,
            [IrFloatOperation.CompareLess] = Cmpltss, [IrFloatOperation.CompareLessOrEqual] = Cmpless,
        }),
        [FloatFormat.Binary64] = new(Movsd, Xorpd, Cvtsi2sdq, Cvttsd2si, Movq, Sqrtsd, Roundsd, Ucomisd, new Dictionary<IrFloatOperation, string>
        {
            [IrFloatOperation.Add] = Addsd, [IrFloatOperation.Subtract] = Subsd, [IrFloatOperation.Multiply] = Mulsd,
            [IrFloatOperation.Divide] = Divsd, [IrFloatOperation.CompareEqual] = Cmpeqsd, [IrFloatOperation.CompareNotEqual] = Cmpneqsd,
            [IrFloatOperation.CompareLess] = Cmpltsd, [IrFloatOperation.CompareLessOrEqual] = Cmplesd,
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
    public static FloatInstructions Of(FloatFormat format) => Formats[format];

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
