using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// What an argument passes to a parameter of type `Fn`, which no pointer carries: a lambda written there, a function
/// by its name, or a parameter of type `Fn` of the caller passed on. The cases are closed.
/// </summary>
public abstract record Passing
{
    private Passing()
    {
    }

    /// <summary>
    /// Whether a parameter of <paramref name="type"/> takes a word of its call: every one but a parameter of type `Fn`,
    /// whose closure arrives after every word instead, and one of type `Unit`, whose one value holds no
    /// byte and so passes nothing.
    /// </summary>
    public static bool Word(CkType type) => type is not (FnType or UnitType);

    /// <summary>A lambda written as the argument, whose body runs where the parameter is called.</summary>
    public sealed record Lambda(HirLambda Written) : Passing;

    /// <summary>A function passed by its name.</summary>
    public sealed record Function(HirFn Named) : Passing;

    /// <summary>
    /// A parameter of type `Fn` of the caller, a function's or a lambda's, passed on: whatever the caller was passed for
    /// it.
    /// </summary>
    public sealed record On(HirLocalParameter Parameter) : Passing;
}
