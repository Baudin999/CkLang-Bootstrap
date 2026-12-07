namespace CkLang.Compiler.Foundation;

/// <summary>
/// The exit statuses a run ends early with, the ways the language ends a run before main returns. The lowering into LIR
/// gives every raise's stub <see cref="UntrappedRaise"/>, the emitter prints it, and the CLI reads both back from a run
/// that ended.
/// </summary>
public static class ExitStatus
{
    /// <summary>The exit status of an untrapped raise of any <see cref="RaiseKind"/>, the code the book names for it.</summary>
    public const int UntrappedRaise = 101;

    /// <summary>The exit status of a program the machine cannot give its stack, from the crt's `_start` before main runs.</summary>
    public const int NoStack = 102;
}
