using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.ToMir;

/// <summary>The one place a scalar literal becomes its value: what a function reads where it is written and a static object holds where it lies.</summary>
public static class Literals
{
    /// <summary>
    /// The value of <paramref name="literal"/>, a value of <paramref name="type"/>: an integer's, a char's or a Bool's, a
    /// float's IEEE 754 encoding, or the count of units of a decimal.
    /// </summary>
    public static Int128 Of(HirExpression literal, CkType type)
    {
        if (literal is HirInteger integer)
        {
            return integer.Known;
        }

        if (literal is HirChar character)
        {
            return character.Value;
        }

        if (literal is HirBool truth)
        {
            return ConcreteBool.Truth(truth.Value);
        }

        if (literal is HirFraction fraction)
        {
            return Fraction(fraction, type);
        }

        throw new InvalidOperationException($"compiler bug: {literal.GetType().Name} is no scalar literal");
    }

    private static Int128 Fraction(HirFraction fraction, CkType type)
    {
        if (type is FloatType)
        {
            return fraction.Known;
        }

        return fraction.Units.Value ?? throw new InvalidOperationException($"the literal `{fraction.Literal.Text}` takes no decimal");
    }
}
