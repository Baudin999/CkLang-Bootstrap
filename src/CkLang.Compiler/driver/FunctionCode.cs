using CkLang.Compiler.Emitters.X86;
using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The code a binary holds for the functions a name or a place in the source selects, as
/// <see cref="CheckedProject.AssemblyNamed"/> and <see cref="CheckedProject.AssemblyAt"/> find them: the functions by
/// their labels, as `fn tower`, each instance of a generic one, or empty when nothing is selected; their text as the
/// emitter wrote it, each one's from its `.type` line to its `.size` line; and, when the binary holds no code for them,
/// <see cref="Missing"/>, why, its text empty.
/// </summary>
public sealed record FunctionCode(string Label, string Text, string? Missing)
{
    private const string LabelSeparator = ", ";

    /// <summary>No code for <paramref name="label"/>, empty when nothing is selected, and why.</summary>
    public static FunctionCode Without(string label, string missing) => new(label, string.Empty, missing);

    /// <summary>
    /// The text <paramref name="assembly"/> holds for each of <paramref name="functions"/>, the lowering's functions a
    /// subject selects; missing when it holds none of them, because the run the binary starts never reaches them.
    /// </summary>
    public static FunctionCode Of(IReadOnlyList<IrFunction> functions, EmittedAssembly assembly)
    {
        var label = string.Join(LabelSeparator, functions.Select(LayoutReport.Label));
        var held = functions.Where(function => assembly.Holds(function.Symbol)).ToList();
        if (held.Count == 0)
        {
            return Without(label, $"the binary holds no code for {label}: the run it starts never reaches it");
        }

        return new FunctionCode(label, string.Concat(held.Select(function => assembly.Of(function.Symbol))), null);
    }
}
