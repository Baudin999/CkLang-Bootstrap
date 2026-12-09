using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// How a parameter of a type passes, the one rule a call and the function it runs share. Two senses of "word" meet
/// here: a parameter is <see cref="Taken"/> as one word of its call, an address included, and its value is
/// <see cref="Passed{T}(CkType, Func{T}, Func{T})"/> as a scalar word or as the address where it lies.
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
    public static T Passed<T>(CkType type, Func<T> word, Func<T> address) => Passed(type, lent: false, word, address);

    /// <summary>
    /// How a call passes a value of <paramref name="type"/> to a parameter, a mut one when <paramref name="lent"/>: as
    /// <see cref="Passed{T}(CkType, Func{T}, Func{T})"/> passes it, but a place lent to a mut parameter always passes as the address
    /// where it lies, a scalar too, so the callee writes it there.
    /// </summary>
    public static T Passed<T>(CkType type, bool lent, Func<T> word, Func<T> address) => type.Scalar && !lent ? word() : address();
}
