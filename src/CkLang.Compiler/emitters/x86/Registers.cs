using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>The low byte of each register a comparison writes its answer into: %rax and each register a slot may live in.</summary>
public static class Registers
{
    private static readonly IReadOnlyDictionary<string, string> LowBytes =
        new[] { (Rax, Al), (Rbx, Bl), (Rbp, Bpl) }
            .Concat(new[] { R10, R11, R12, R13, R14, R15 }.Select(quad => (quad, quad + ByteSuffix)))
            .ToDictionary(pair => pair.Item1, pair => pair.Item2);

    /// <summary>The low byte of the register <paramref name="quad"/>.</summary>
    public static string LowByte(string quad) => LowBytes[quad];
}
