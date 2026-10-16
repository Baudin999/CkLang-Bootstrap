using CkLang.Compiler.Foundation;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// How one CkLang function calls another. The caller writes each argument word into the register of its place in
/// <see cref="Arguments"/> and calls; the callee returns its word in %rax. The callee saves every register its
/// allocation gives a slot and restores it before it returns, so each slot of the caller keeps its value across the
/// call. The argument registers and %rax are scratch, which no slot lives in, so no value is held in them across a call.
/// </summary>
public static class CallingConvention
{
    /// <summary>The argument registers in order, one for each of <see cref="CallingLimits.MostParameters"/>.</summary>
    private static readonly IReadOnlyList<string> Arguments = new[] { Rdi, Rsi, Rdx, Rcx, R8, R9 }[..CallingLimits.MostParameters];

    /// <summary>The register the callee returns its word in.</summary>
    public const string Result = Rax;

    /// <summary>The register each of <paramref name="count"/> arguments arrives in, by its place among them.</summary>
    public static IReadOnlyList<string> Of(int count) =>
        count <= CallingLimits.MostParameters
            ? [.. Arguments.Take(count)]
            : throw new InvalidOperationException($"compiler bug: a call of {count} arguments reached the emitter, which passes {CallingLimits.MostParameters}");
}
