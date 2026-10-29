using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// How one CkLang function calls another. The caller writes each word the LIR puts on the stack at its offset in its
/// outgoing area, then each word the LIR puts in a register into the register of its place in <see cref="Arguments"/>,
/// and calls; the callee returns its word in %rax. The callee saves every register its allocation gives a slot and
/// restores it before it returns, so each slot of the caller keeps its value across the call. The argument registers and
/// %rax are scratch, which no slot lives in, so no value is held in them across a call.
/// </summary>
public static class CallingConvention
{
    /// <summary>The argument registers in order, one for each of the target's <see cref="IrTarget.ArgumentRegisters"/>.</summary>
    private static readonly IReadOnlyList<string> Arguments = new[] { Rdi, Rsi, Rdx, Rcx, R8, R9 }[..IrTarget.ArgumentRegisters];

    /// <summary>The register the callee returns its word in.</summary>
    public const string Result = Rax;

    /// <summary>The register each of <paramref name="count"/> words the LIR passes in registers travels in, by its place among them.</summary>
    public static IReadOnlyList<string> Of(int count) =>
        count <= Arguments.Count
            ? [.. Arguments.Take(count)]
            : throw new InvalidOperationException($"compiler bug: the LIR passes {count} words in registers, past the target's {Arguments.Count}");
}
