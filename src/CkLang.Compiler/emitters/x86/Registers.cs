using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// The registers by width, and how a scalar of each kind loads into one. A load extends to 64 bits: a signed
/// scalar by its sign, an unsigned one with zeroes, which a 32-bit `movl` does by itself.
/// </summary>
public static class Registers
{
    /// <summary>The widths a register's names go by, widest first.</summary>
    private static readonly IReadOnlyList<int> Widths = [QuadBytes, LongBytes, WordBytes, ByteBytes];

    /// <summary>The name of each width of the scratch %rax and %rcx and of each register a slot may live in.</summary>
    private static readonly IReadOnlyDictionary<(string Quad, int Bytes), string> Names =
        new[]
            {
                [Rax, Eax, Ax, Al], [Rcx, Ecx, Cx, Cl], [Rbx, Ebx, Bx, Bl], [Rbp, Ebp, Bp, Bpl],
                Numbered(R8), Numbered(R9), Numbered(R10), Numbered(R11),
                Numbered(R12), Numbered(R13), Numbered(R14), Numbered(R15),
            }
            .SelectMany(names => names.Zip(Widths, (name, bytes) => (Key: (names[0], bytes), Name: name)))
            .ToDictionary(named => named.Key, named => named.Name);

    private static readonly IReadOnlyDictionary<IrScalar, (string Mnemonic, int Into)> Loads =
        new Dictionary<IrScalar, (string Mnemonic, int Into)>
        {
            [new IrScalar(QuadBytes, true)] = (Movq, QuadBytes),
            [new IrScalar(QuadBytes, false)] = (Movq, QuadBytes),
            [new IrScalar(LongBytes, true)] = (Movslq, QuadBytes),
            [new IrScalar(LongBytes, false)] = (Movl, LongBytes),
            [new IrScalar(WordBytes, true)] = (Movswq, QuadBytes),
            [new IrScalar(WordBytes, false)] = (Movzwq, QuadBytes),
            [new IrScalar(ByteBytes, true)] = (Movsbq, QuadBytes),
            [new IrScalar(ByteBytes, false)] = (Movzbq, QuadBytes),
        };

    /// <summary>The `mov` that stores an immediate of each width, which names the width itself.</summary>
    private static readonly IReadOnlyDictionary<int, string> Stores = new Dictionary<int, string>
    {
        [QuadBytes] = Movq, [LongBytes] = Movl, [WordBytes] = Movw, [ByteBytes] = Movb,
    };

    /// <summary>The part of the register <paramref name="quad"/> names that is <paramref name="bytes"/> wide.</summary>
    public static string Named(string quad, int bytes) => Names[(quad, bytes)];

    private static string[] Numbered(string quad) => [quad, quad + LongSuffix, quad + WordSuffix, quad + ByteSuffix];

    /// <summary>The `mov` that stores an immediate into a scalar <paramref name="bytes"/> wide.</summary>
    public static string Store(int bytes) => Stores[bytes];

    /// <summary>Loads the scalar at <paramref name="memory"/> into all 64 bits of <paramref name="quad"/>.</summary>
    public static void Load(AsmWriter writer, IrScalar kind, string memory, string quad)
    {
        var (mnemonic, into) = Loads[kind];
        writer.Op(mnemonic, memory, Named(quad, into));
    }
}
