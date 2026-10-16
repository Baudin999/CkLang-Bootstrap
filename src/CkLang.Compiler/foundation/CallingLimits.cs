namespace CkLang.Compiler.Foundation;

/// <summary>What every back-end stage takes from the calling convention.</summary>
public static class CallingLimits
{
    /// <summary>The most parameters a function takes: the calling convention passes each in a register of its own.</summary>
    public const int MostParameters = 6;
}
