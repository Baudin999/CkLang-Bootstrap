namespace CkLang.Compiler.Ir;

/// <summary>
/// The two banks of <see cref="IrRegister"/>: the registers a word slot takes, and those a float slot takes; and the
/// float registers a call's floats travel in.
/// </summary>
public static class IrRegisters
{
    /// <summary>The float registers a call's floats travel in, float i in the i-th, one for each of <see cref="IrTarget.FloatArgumentRegisters"/>.</summary>
    public static IReadOnlyList<IrFloatRegister> FloatArguments { get; } = [.. Enum.GetValues<IrFloatRegister>().Take(IrTarget.FloatArgumentRegisters)];

    /// <summary>The registers a word slot takes, in the order the allocation hands them out.</summary>
    public static IReadOnlyList<IrRegister> Words { get; } = [IrRegister.Rbx, IrRegister.Rbp, IrRegister.R12, IrRegister.R13, IrRegister.R14, IrRegister.R15];

    /// <summary>The registers a float slot takes, in the order the allocation hands them out.</summary>
    public static IReadOnlyList<IrRegister> Floats { get; } =
    [
        IrRegister.Xmm8, IrRegister.Xmm9, IrRegister.Xmm10, IrRegister.Xmm11, IrRegister.Xmm12, IrRegister.Xmm13, IrRegister.Xmm14,
        IrRegister.Xmm15,
    ];

    /// <summary>The register an indirect location's address goes through when the slot that holds it lives in memory.</summary>
    public const IrWordRegister AddressBase = IrWordRegister.Rsi;

    /// <summary>
    /// The register a location's index goes through when its slot lives in memory or its stride is no scale an address
    /// takes, which the index is then multiplied by into it.
    /// </summary>
    public const IrWordRegister AddressIndex = IrWordRegister.Rdx;

    /// <summary>Whether <paramref name="register"/> is a float register, which a float slot takes.</summary>
    public static bool Float(IrRegister register) => Floats.Contains(register);
}
