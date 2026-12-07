using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// How a parameter of a type passes, the one rule a call and the function it runs share. Two senses of "word" meet
/// here: a parameter is <see cref="Taken"/> as one word of its call, an address included, and its value is
/// <see cref="Passed"/> as a scalar word or as the address where it lies.
/// </summary>
public static class ParameterPassing
{
    /// <summary>
    /// Whether a parameter of <paramref name="type"/> takes one word of its call, a scalar or the address of a value
    /// stored in bytes: every one but a parameter of type `Fn`, whose closure arrives after every word instead, and
    /// one of type `Unit`, whose one value holds no byte and so passes nothing.
    /// </summary>
    public static bool Taken(CkType type) => type is not (FnType or UnitType);

    /// <summary>
    /// How a call passes a value of <paramref name="type"/>: <paramref name="word"/> for a scalar, which a word holds,
    /// and <paramref name="address"/> for any other value, which passes as the address where it lies.
    /// </summary>
    public static T Passed<T>(CkType type, Func<T> word, Func<T> address) => type.Scalar ? word() : address();
}
