using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// The SSE instructions over one float format, each the one an instruction of LIR names at that format: the scalar
/// single-precision ones over a binary32, and the scalar double-precision ones over a binary64. <see cref="Move"/>
/// moves a float, <see cref="Negate"/> flips its sign bit by a mask, <see cref="FromWord"/> converts a signed word,
/// <see cref="Bits"/> moves its bits into a word register of its width, and <see cref="Operations"/> holds each
/// arithmetic operation and compare.
/// </summary>
public sealed record FloatInstructions(string Move, string Negate, string FromWord, string Bits, IReadOnlyDictionary<IrFloatOperation, string> Operations)
{
    private static readonly IReadOnlyDictionary<FloatFormat, FloatInstructions> Formats = new Dictionary<FloatFormat, FloatInstructions>
    {
        [FloatFormat.Binary32] = new(Movss, Xorps, Cvtsi2ssq, Movd, new Dictionary<IrFloatOperation, string>
        {
            [IrFloatOperation.Add] = Addss, [IrFloatOperation.Subtract] = Subss, [IrFloatOperation.Multiply] = Mulss,
            [IrFloatOperation.Divide] = Divss, [IrFloatOperation.CompareEqual] = Cmpeqss, [IrFloatOperation.CompareNotEqual] = Cmpneqss,
            [IrFloatOperation.CompareLess] = Cmpltss, [IrFloatOperation.CompareLessOrEqual] = Cmpless,
        }),
        [FloatFormat.Binary64] = new(Movsd, Xorpd, Cvtsi2sdq, Movq, new Dictionary<IrFloatOperation, string>
        {
            [IrFloatOperation.Add] = Addsd, [IrFloatOperation.Subtract] = Subsd, [IrFloatOperation.Multiply] = Mulsd,
            [IrFloatOperation.Divide] = Divsd, [IrFloatOperation.CompareEqual] = Cmpeqsd, [IrFloatOperation.CompareNotEqual] = Cmpneqsd,
            [IrFloatOperation.CompareLess] = Cmpltsd, [IrFloatOperation.CompareLessOrEqual] = Cmplesd,
        }),
    };

    /// <summary>The instructions over <paramref name="format"/>.</summary>
    public static FloatInstructions Of(FloatFormat format) => Formats[format];
}
