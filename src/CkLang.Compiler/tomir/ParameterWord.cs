using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.ToMir;

/// <summary>Which parameters of a call take a word of it.</summary>
public static class ParameterWord
{
    /// <summary>
    /// Whether a parameter of <paramref name="type"/> takes a word of its call: every one but a parameter of type `Fn`,
    /// whose closure arrives after every word instead, and one of type `Unit`, whose one value holds no
    /// byte and so passes nothing.
    /// </summary>
    public static bool Taken(CkType type) => type is not (FnType or UnitType);
}
