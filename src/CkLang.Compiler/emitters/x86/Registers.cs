using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>The names of the registers LIR names: a word register's by width, as <see cref="IrTarget.Widths"/> lists them, and a float register's one.</summary>
public static class Registers
{
    /// <summary>The name of each width of each word register.</summary>
    private static readonly IReadOnlyDictionary<(IrRegister Register, int Bits), string> Words =
        new Dictionary<IrRegister, string[]>
            {
                [IrRegister.Rax] = [Rax, Eax, Ax, Al],
                [IrRegister.Rcx] = [Rcx, Ecx, Cx, Cl],
                [IrRegister.Rdx] = [Rdx, Edx, Dx, Dl],
                [IrRegister.Rbx] = [Rbx, Ebx, Bx, Bl],
                [IrRegister.Rsp] = [Rsp, Esp, Sp, Spl],
                [IrRegister.Rbp] = [Rbp, Ebp, Bp, Bpl],
                [IrRegister.Rsi] = [Rsi, Esi, Si, Sil],
                [IrRegister.Rdi] = [Rdi, Edi, Di, Dil],
                [IrRegister.R8] = Numbered(R8),
                [IrRegister.R9] = Numbered(R9),
                [IrRegister.R12] = Numbered(R12),
                [IrRegister.R13] = Numbered(R13),
                [IrRegister.R14] = Numbered(R14),
                [IrRegister.R15] = Numbered(R15),
            }
            .SelectMany(names => names.Value.Zip(IrTarget.Widths, (name, bits) => (Key: (names.Key, bits), Name: name)))
            .ToDictionary(named => named.Key, named => named.Name);

    /// <summary>The name of each float register, %xmm0 to %xmm15.</summary>
    private static readonly IReadOnlyDictionary<IrRegister, string> Floats =
        Enum.GetValues<IrRegister>().SkipWhile(register => register != IrRegister.Xmm0)
            .Select((register, number) => (register, number))
            .ToDictionary(each => each.register, each => FloatRegister + AsmWriter.Number(each.number));

    /// <summary>The name of the low <paramref name="bits"/> of the word register <paramref name="register"/>, or the float register's one name.</summary>
    public static string Named(IrRegister register, int bits)
    {
        if (Floats.TryGetValue(register, out var name))
        {
            return name;
        }

        return Words[(register, bits)];
    }

    /// <summary>The name of all 64 bits of <paramref name="register"/>.</summary>
    public static string Quad(IrRegister register) => Named(register, Word.Bits);

    /// <summary>The names of one of %r8 to %r15 by width: the quad's own, then its suffixes.</summary>
    private static string[] Numbered(string quad) => [quad, quad + LongSuffix, quad + ShortSuffix, quad + ByteSuffix];
}
