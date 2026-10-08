using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// The scratch registers by width, and how a scalar of each kind loads into one. A load extends to 64 bits: a signed
/// scalar by its sign, an unsigned one with zeroes, which a 32-bit `movl` does by itself.
/// </summary>
public static class Registers
{
    private static readonly IReadOnlyDictionary<(string Quad, int Bytes), string> Names =
        new Dictionary<(string Quad, int Bytes), string>
        {
            [(Rax, QuadBytes)] = Rax, [(Rax, LongBytes)] = Eax, [(Rax, WordBytes)] = Ax, [(Rax, ByteBytes)] = Al,
            [(Rcx, QuadBytes)] = Rcx, [(Rcx, LongBytes)] = Ecx, [(Rcx, WordBytes)] = Cx, [(Rcx, ByteBytes)] = Cl,
        };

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

    /// <summary>The part of %rax or %rcx, named by <paramref name="quad"/>, that is <paramref name="bytes"/> wide.</summary>
    public static string Named(string quad, int bytes) => Names[(quad, bytes)];

    /// <summary>The `mov` that stores an immediate into a scalar <paramref name="bytes"/> wide.</summary>
    public static string Store(int bytes) => Stores[bytes];

    /// <summary>Loads the scalar at <paramref name="memory"/> into all 64 bits of <paramref name="quad"/>.</summary>
    public static void Load(AsmWriter writer, IrScalar kind, string memory, string quad)
    {
        var (mnemonic, into) = Loads[kind];
        writer.Op(mnemonic, memory, Named(quad, into));
    }
}
