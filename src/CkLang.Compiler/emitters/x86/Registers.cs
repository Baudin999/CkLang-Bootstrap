using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>The names of the registers LIR names: a word register's by width, as <see cref="Word.Widths"/> lists them, and a float register's one.</summary>
public static class Registers
{
    /// <summary>The name of each width of each word register.</summary>
    private static readonly IReadOnlyDictionary<(IrRegister Register, int Bits), string> Words =
        new Dictionary<IrRegister, string[]>
            {
                [IrRegister.Rax] = ["%rax", "%eax", "%ax", "%al"],
                [IrRegister.Rcx] = ["%rcx", "%ecx", "%cx", "%cl"],
                [IrRegister.Rdx] = ["%rdx", "%edx", "%dx", "%dl"],
                [IrRegister.Rbx] = ["%rbx", "%ebx", "%bx", "%bl"],
                [IrRegister.Rsp] = ["%rsp", "%esp", "%sp", "%spl"],
                [IrRegister.Rbp] = ["%rbp", "%ebp", "%bp", "%bpl"],
                [IrRegister.Rsi] = ["%rsi", "%esi", "%si", "%sil"],
                [IrRegister.Rdi] = ["%rdi", "%edi", "%di", "%dil"],
                [IrRegister.R8] = ["%r8", "%r8d", "%r8w", "%r8b"],
                [IrRegister.R9] = ["%r9", "%r9d", "%r9w", "%r9b"],
                [IrRegister.R12] = ["%r12", "%r12d", "%r12w", "%r12b"],
                [IrRegister.R13] = ["%r13", "%r13d", "%r13w", "%r13b"],
                [IrRegister.R14] = ["%r14", "%r14d", "%r14w", "%r14b"],
                [IrRegister.R15] = ["%r15", "%r15d", "%r15w", "%r15b"],
            }
            .SelectMany(names => names.Value.Zip(Word.Widths, (name, bits) => (Key: (names.Key, bits), Name: name)))
            .ToDictionary(named => named.Key, named => named.Name);

    /// <summary>The name of each float register.</summary>
    private static readonly IReadOnlyDictionary<IrRegister, string> Floats = new Dictionary<IrRegister, string>
    {
        [IrRegister.Xmm0] = "%xmm0", [IrRegister.Xmm1] = "%xmm1", [IrRegister.Xmm2] = "%xmm2", [IrRegister.Xmm3] = "%xmm3",
        [IrRegister.Xmm4] = "%xmm4", [IrRegister.Xmm5] = "%xmm5", [IrRegister.Xmm6] = "%xmm6", [IrRegister.Xmm7] = "%xmm7",
        [IrRegister.Xmm8] = "%xmm8", [IrRegister.Xmm9] = "%xmm9", [IrRegister.Xmm10] = "%xmm10", [IrRegister.Xmm11] = "%xmm11",
        [IrRegister.Xmm12] = "%xmm12", [IrRegister.Xmm13] = "%xmm13", [IrRegister.Xmm14] = "%xmm14", [IrRegister.Xmm15] = "%xmm15",
    };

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
}
