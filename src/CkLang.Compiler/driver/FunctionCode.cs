namespace CkLang.Compiler.Driver;

/// <summary>
/// The code a binary holds for the function a place in the source names, as <see cref="CheckedProject.AssemblyAt"/>
/// finds it: the function by its label, as `fn tower`, each instance of a generic one, or empty when the place names
/// none; its text as the emitter wrote it, each instance's from its `.type` line to its `.size` line; and, when the
/// binary holds no code for it, <see cref="Missing"/>, why, its text empty.
/// </summary>
public sealed record FunctionCode(string Label, string Text, string? Missing)
{
    /// <summary>No code for <paramref name="label"/>, empty when the place names no function, and why.</summary>
    public static FunctionCode Without(string label, string missing) => new(label, string.Empty, missing);
}
