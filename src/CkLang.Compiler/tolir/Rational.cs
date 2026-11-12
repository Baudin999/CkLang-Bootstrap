using System.Numerics;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// An exact fraction, in lowest terms with a positive denominator, so two equal values are equal records. The simplex
/// method of <see cref="LinearProgram"/> computes in it, so no rounding moves a vertex. The default value is 0.
/// </summary>
public readonly record struct Rational
{
    private readonly BigInteger _denominatorLessOne;

    /// <summary>The fraction <paramref name="numerator"/> over <paramref name="denominator"/>, which is not 0.</summary>
    public Rational(BigInteger numerator, BigInteger denominator)
    {
        if (denominator.IsZero)
        {
            throw new InvalidOperationException("compiler bug: a fraction over 0");
        }

        if (denominator.Sign < 0)
        {
            numerator = -numerator;
            denominator = -denominator;
        }

        var common = BigInteger.GreatestCommonDivisor(numerator, denominator);
        Numerator = numerator / common;
        _denominatorLessOne = (denominator / common) - 1;
    }

    /// <summary>The numerator, which carries the sign.</summary>
    public BigInteger Numerator { get; }

    /// <summary>The denominator, at least 1, kept less one so the default value is 0 over 1.</summary>
    public BigInteger Denominator => _denominatorLessOne + 1;

    /// <summary>0, the default value.</summary>
    public static Rational Zero => default;

    /// <summary>Whether the fraction is a whole number.</summary>
    public bool IsInteger => Denominator.IsOne;

    /// <summary>-1, 0 or 1, as the fraction is below, at or above 0.</summary>
    public int Sign => Numerator.Sign;

    /// <summary>The greatest whole number not above the fraction.</summary>
    public BigInteger Floor
    {
        get
        {
            var quotient = BigInteger.DivRem(Numerator, Denominator, out var remainder);
            if (remainder.Sign < 0)
            {
                return quotient - 1;
            }

            return quotient;
        }
    }

    /// <summary>The least whole number not below the fraction.</summary>
    public BigInteger Ceiling
    {
        get
        {
            if (IsInteger)
            {
                return Numerator;
            }

            return Floor + 1;
        }
    }

    /// <summary>The whole number <paramref name="value"/>.</summary>
    public static implicit operator Rational(BigInteger value) => new(value, 1);

    /// <summary>The sum.</summary>
    public static Rational operator +(Rational left, Rational right) =>
        new((left.Numerator * right.Denominator) + (right.Numerator * left.Denominator), left.Denominator * right.Denominator);

    /// <summary>The difference.</summary>
    public static Rational operator -(Rational left, Rational right) =>
        new((left.Numerator * right.Denominator) - (right.Numerator * left.Denominator), left.Denominator * right.Denominator);

    /// <summary>The product.</summary>
    public static Rational operator *(Rational left, Rational right) =>
        new(left.Numerator * right.Numerator, left.Denominator * right.Denominator);

    /// <summary>The quotient, by a fraction that is not 0.</summary>
    public static Rational operator /(Rational left, Rational right) =>
        new(left.Numerator * right.Denominator, left.Denominator * right.Numerator);

    /// <summary>Whether <paramref name="left"/> is below <paramref name="right"/>.</summary>
    public static bool operator <(Rational left, Rational right) => (left - right).Sign < 0;

    /// <summary>Whether <paramref name="left"/> is above <paramref name="right"/>.</summary>
    public static bool operator >(Rational left, Rational right) => (left - right).Sign > 0;

    /// <summary>Whether <paramref name="left"/> is not above <paramref name="right"/>.</summary>
    public static bool operator <=(Rational left, Rational right) => (left - right).Sign <= 0;

    /// <summary>Whether <paramref name="left"/> is not below <paramref name="right"/>.</summary>
    public static bool operator >=(Rational left, Rational right) => (left - right).Sign >= 0;
}
