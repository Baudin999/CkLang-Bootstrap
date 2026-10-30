using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// The registers by width, and how a scalar of each format loads into one and stores from one. A load extends to 64
/// bits: a signed scalar by its sign, an unsigned one with zeroes, which a 32-bit `movl` does by itself.
/// </summary>
public static class Registers
{
    public const int QuadBits = 64;
    public const int LongBits = 32;
    public const int WordBits = 16;
    public const int ByteBits = 8;

    /// <summary>The widths a register's names go by, widest first.</summary>
    public static readonly IReadOnlyList<int> Widths = [QuadBits, LongBits, WordBits, ByteBits];

    /// <summary>The name of each width of the scratch %rax and %rcx and of each register a slot may live in.</summary>
    private static readonly IReadOnlyDictionary<(string Quad, int Bits), string> Names =
        new string[][] { [Rax, Eax, Ax, Al], [Rcx, Ecx, Cx, Cl], [Rbx, Ebx, Bx, Bl], [Rbp, Ebp, Bp, Bpl] }
            .Concat(new[] { R12, R13, R14, R15 }.Select(quad => new[] { quad, quad + LongSuffix, quad + WordSuffix, quad + ByteSuffix }))
            .SelectMany(names => names.Zip(Widths, (name, bits) => (Key: (names[0], bits), Name: name)))
            .ToDictionary(named => named.Key, named => named.Name);

    /// <summary>The `mov` that loads a scalar of each format into a register, and the width of the register it names.</summary>
    private static readonly IReadOnlyDictionary<IntegerFormat, (string Mnemonic, int Into)> Loads =
        new Dictionary<IntegerFormat, (string Mnemonic, int Into)>
        {
            [new(QuadBits, true)] = (Movq, QuadBits),
            [new(QuadBits, false)] = (Movq, QuadBits),
            [new(LongBits, true)] = (Movslq, QuadBits),
            [new(LongBits, false)] = (Movl, LongBits),
            [new(WordBits, true)] = (Movswq, QuadBits),
            [new(WordBits, false)] = (Movzwq, QuadBits),
            [new(ByteBits, true)] = (Movsbq, QuadBits),
            [new(ByteBits, false)] = (Movzbq, QuadBits),
        };

    /// <summary>The `mov` that stores an immediate of each width, which names the width itself.</summary>
    private static readonly IReadOnlyDictionary<int, string> Stores = new Dictionary<int, string>
    {
        [QuadBits] = Movq, [LongBits] = Movl, [WordBits] = Movw, [ByteBits] = Movb,
    };

    /// <summary>The name of each register a slot may live in.</summary>
    private static readonly IReadOnlyDictionary<IrRegister, string> Quads = new Dictionary<IrRegister, string>
    {
        [IrRegister.Rbx] = Rbx, [IrRegister.Rbp] = Rbp, [IrRegister.R12] = R12, [IrRegister.R13] = R13,
        [IrRegister.R14] = R14, [IrRegister.R15] = R15, [IrRegister.Xmm8] = Xmm(8), [IrRegister.Xmm9] = Xmm(9),
        [IrRegister.Xmm10] = Xmm(10), [IrRegister.Xmm11] = Xmm(11), [IrRegister.Xmm12] = Xmm(12), [IrRegister.Xmm13] = Xmm(13),
        [IrRegister.Xmm14] = Xmm(14), [IrRegister.Xmm15] = Xmm(15),
    };

    /// <summary>The name of <paramref name="register"/>: the 64-bit one of a word register, and a float register's own.</summary>
    public static string Quad(IrRegister register) => Quads[register];

    /// <summary>The name of the float register <paramref name="register"/>, %xmm i for <see cref="IrFloatRegister"/> i.</summary>
    public static string Float(IrFloatRegister register) => Xmm((int)register);

    private static string Xmm(int number) => FloatRegister + AsmWriter.Number(number);

    /// <summary>The part of the register <paramref name="quad"/> names that is <paramref name="bits"/> wide.</summary>
    public static string Named(string quad, int bits) => Names[(quad, bits)];

    /// <summary>The `mov` that stores an immediate into a scalar <paramref name="bits"/> wide.</summary>
    public static string Store(int bits) => Stores[bits];

    /// <summary>Loads the scalar of <paramref name="format"/> at <paramref name="memory"/> into all 64 bits of <paramref name="quad"/>.</summary>
    public static void Load(AsmWriter writer, IntegerFormat format, string memory, string quad)
    {
        var (mnemonic, into) = Loads[format];
        writer.Op(mnemonic, memory, Named(quad, into));
    }
}
