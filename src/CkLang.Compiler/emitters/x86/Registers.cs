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
    /// <summary>The name of each width, as <see cref="IrTarget.Widths"/> lists them, of each word register LIR names and of each register a slot may live in.</summary>
    private static readonly IReadOnlyDictionary<(string Quad, int Bits), string> Names =
        new string[][]
            {
                [Rax, Eax, Ax, Al], [Rcx, Ecx, Cx, Cl], [Rdx, Edx, Dx, Dl], [Rsi, Esi, Si, Sil], [Rdi, Edi, Di, Dil], [Rbx, Ebx, Bx, Bl],
                [Rbp, Ebp, Bp, Bpl],
            }
            .Concat(new[] { R12, R13, R14, R15 }.Select(quad => new[] { quad, quad + LongSuffix, quad + ShortSuffix, quad + ByteSuffix }))
            .SelectMany(names => names.Zip(IrTarget.Widths, (name, bits) => (Key: (names[0], bits), Name: name)))
            .ToDictionary(named => named.Key, named => named.Name);

    /// <summary>The name of each word register LIR names.</summary>
    private static readonly IReadOnlyDictionary<IrWordRegister, string> Words = new Dictionary<IrWordRegister, string>
    {
        [IrWordRegister.Rax] = Rax, [IrWordRegister.Rcx] = Rcx, [IrWordRegister.Rdx] = Rdx, [IrWordRegister.Rsi] = Rsi, [IrWordRegister.Rdi] = Rdi,
    };

    /// <summary>The `mov` that loads a scalar of each format into a register, and the width of the register it names.</summary>
    private static readonly IReadOnlyDictionary<IntegerFormat, (string Mnemonic, int Into)> Loads =
        new Dictionary<IntegerFormat, (string Mnemonic, int Into)>
        {
            [new(Word.Bits, true)] = (Movq, Word.Bits),
            [new(Word.Bits, false)] = (Movq, Word.Bits),
            [new(IrTarget.LongBits, true)] = (Movslq, Word.Bits),
            [new(IrTarget.LongBits, false)] = (Movl, IrTarget.LongBits),
            [new(IrTarget.ShortBits, true)] = (Movswq, Word.Bits),
            [new(IrTarget.ShortBits, false)] = (Movzwq, Word.Bits),
            [new(Word.ByteBits, true)] = (Movsbq, Word.Bits),
            [new(Word.ByteBits, false)] = (Movzbq, Word.Bits),
        };

    /// <summary>The `mov` that stores an immediate of each width, which names the width itself.</summary>
    private static readonly IReadOnlyDictionary<int, string> Stores = new Dictionary<int, string>
    {
        [Word.Bits] = Movq, [IrTarget.LongBits] = Movl, [IrTarget.ShortBits] = Movw, [Word.ByteBits] = Movb,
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

    /// <summary>The 64-bit name of the word register <paramref name="register"/>.</summary>
    public static string Quad(IrWordRegister register) => Words[register];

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
