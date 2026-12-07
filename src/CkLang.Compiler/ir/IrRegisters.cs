namespace CkLang.Compiler.Ir;

/// <summary>
/// The banks of <see cref="IrRegister"/>: the registers a word slot takes, and those a float slot takes; the registers
/// a call's words and floats travel in; and the registers a call's result comes back in.
/// </summary>
public static class IrRegisters
{
    /// <summary>The registers a call's words travel in, word i in the i-th, one for each of <see cref="IrTarget.ArgumentRegisters"/>.</summary>
    public static IReadOnlyList<IrRegister> WordArguments { get; } =
        [IrRegister.Rdi, IrRegister.Rsi, IrRegister.Rdx, IrRegister.Rcx, IrRegister.R8, IrRegister.R9];

    /// <summary>The float registers a call's floats travel in, float i in the i-th, one for each of <see cref="IrTarget.FloatArgumentRegisters"/>.</summary>
    public static IReadOnlyList<IrRegister> FloatArguments { get; } =
    [
        IrRegister.Xmm0, IrRegister.Xmm1, IrRegister.Xmm2, IrRegister.Xmm3, IrRegister.Xmm4, IrRegister.Xmm5, IrRegister.Xmm6,
        IrRegister.Xmm7,
    ];

    /// <summary>The register a call returns its word in.</summary>
    public const IrRegister WordResult = IrRegister.Rax;

    /// <summary>The register a call returns its float in.</summary>
    public const IrRegister FloatResult = IrRegister.Xmm0;

    /// <summary>The registers a word slot takes, in the order the allocation hands them out.</summary>
    public static IReadOnlyList<IrRegister> Words { get; } = [IrRegister.Rbx, IrRegister.Rbp, IrRegister.R12, IrRegister.R13, IrRegister.R14, IrRegister.R15];

    /// <summary>The registers a float slot takes, in the order the allocation hands them out.</summary>
    public static IReadOnlyList<IrRegister> Floats { get; } =
    [
        IrRegister.Xmm8, IrRegister.Xmm9, IrRegister.Xmm10, IrRegister.Xmm11, IrRegister.Xmm12, IrRegister.Xmm13, IrRegister.Xmm14,
        IrRegister.Xmm15,
    ];

    /// <summary>Whether <paramref name="register"/> is a float register, %xmm0 to %xmm15: one a call's floats travel in, or one a float slot takes.</summary>
    public static bool Float(IrRegister register) => FloatArguments.Contains(register) || Floats.Contains(register);
}
