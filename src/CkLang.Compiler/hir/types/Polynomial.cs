using System.Globalization;
using System.Numerics;
using System.Text;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// A polynomial over value parameters with integer coefficients of any size, so no arithmetic on sizes overflows, in
/// its one normal form: each product of factors once,
/// its factors in one order, no term whose coefficient is 0, and the terms of the highest degree first, the number last.
/// Two polynomials are equal when their normal forms are, so `m * n + 2 - 2` is `n * m`, and equality, matching and
/// printing all read the normal form.
/// </summary>
public sealed class Polynomial : IEquatable<Polynomial>
{
    private Polynomial(IReadOnlyList<Monomial> terms)
    {
        Terms = terms;
    }

    /// <summary>The terms, each a coefficient and its factors, in normal form.</summary>
    public IReadOnlyList<Monomial> Terms { get; }

    /// <summary>The polynomial that is <paramref name="value"/> alone.</summary>
    public static Polynomial Number(BigInteger value) => Normal([new Monomial(value, [])]);

    /// <summary>The polynomial that is the value parameter <paramref name="parameter"/> alone.</summary>
    public static Polynomial Of(TypeParameter parameter) => Normal([new Monomial(1, [parameter])]);

    /// <summary>The number this polynomial is when it names no value parameter; else null.</summary>
    public BigInteger? Constant => Terms switch
    {
        [] => 0,
        [{ Factors: [] } only] => only.Coefficient,
        _ => null,
    };

    /// <summary>The value parameter this polynomial is when it is one value parameter alone; else null.</summary>
    public TypeParameter? Parameter
    {
        get
        {
            if (Terms is [{ Factors: [var only] } term] && term.Coefficient == 1)
            {
                return only;
            }

            return null;
        }
    }

    /// <summary>Each value parameter a term names, once, in the order of the factors.</summary>
    public IReadOnlyList<TypeParameter> Parameters
    {
        get
        {
            var named = Terms.SelectMany(term => term.Factors).Distinct().ToList();
            named.Sort(Monomial.Compare);
            return named;
        }
    }

    /// <summary>
    /// Whether this polynomial is at least 0 whatever numbers its value parameters stand for: no coefficient is negative,
    /// and each value parameter is of a type that holds no negative number.
    /// </summary>
    public bool Natural
    {
        get
        {
            foreach (var term in Terms)
            {
                if (term.Coefficient < 0)
                {
                    return false;
                }

                if (!term.Factors.All(factor => factor.Value is IntegerType { Signed: false }))
                {
                    return false;
                }
            }

            return true;
        }
    }

    /// <summary>
    /// Whether this polynomial is at most <paramref name="bound"/> whatever numbers its value parameters stand for: what
    /// is left when it is taken from the bound is natural, so `n` is at most `n + m`, and 0 at most any size.
    /// </summary>
    public bool AtMost(Polynomial bound) => bound.Minus(this).Natural;

    public Polynomial Plus(Polynomial other) => Normal([.. Terms, .. other.Terms]);

    public Polynomial Minus(Polynomial other) => Plus(other.Scaled(-1));

    public Polynomial Times(Polynomial other)
    {
        var products = new List<Monomial>();
        foreach (var term in Terms)
        {
            foreach (var by in other.Terms)
            {
                products.Add(new Monomial(term.Coefficient * by.Coefficient, [.. term.Factors, .. by.Factors]));
            }
        }

        return Normal(products);
    }

    /// <summary>This polynomial with each value parameter replaced by the polynomial <paramref name="replace"/> gives for it.</summary>
    public Polynomial Over(Func<TypeParameter, Polynomial> replace)
    {
        var sum = Number(0);
        foreach (var term in Terms)
        {
            var product = Number(term.Coefficient);
            foreach (var factor in term.Factors)
            {
                product = product.Times(replace(factor));
            }

            sum = sum.Plus(product);
        }

        return sum;
    }

    /// <summary>
    /// This polynomial as `sign * parameter + others`, where <paramref name="parameter"/> stands in one term alone, added or
    /// subtracted, and in no other term: the form a known number undoes by adding and subtracting, never by dividing.
    /// Null when <paramref name="parameter"/> stands in a product or more than once.
    /// </summary>
    public (BigInteger Sign, Polynomial Others)? Alone(TypeParameter parameter)
    {
        var holding = Terms.Where(term => term.Factors.Contains(parameter)).ToList();
        if (holding is not [{ Factors: [_] } only])
        {
            return null;
        }

        if (BigInteger.Abs(only.Coefficient) != 1)
        {
            return null;
        }

        return (only.Coefficient, Normal([.. Terms.Where(term => term != only)]));
    }

    private Polynomial Scaled(BigInteger by) => Normal([.. Terms.Select(term => term with { Coefficient = term.Coefficient * by })]);

    /// <summary>The normal form of the sum of <paramref name="terms"/>.</summary>
    private static Polynomial Normal(IEnumerable<Monomial> terms)
    {
        var sorted = terms.Select(term => term.Sorted()).ToList();
        sorted.Sort(Monomial.Order);
        var merged = new List<Monomial>();
        foreach (var term in sorted)
        {
            if (merged.Count > 0 && Monomial.Order(merged[^1], term) == 0)
            {
                merged[^1] = merged[^1] with { Coefficient = merged[^1].Coefficient + term.Coefficient };
                continue;
            }

            merged.Add(term);
        }

        return new Polynomial([.. merged.Where(term => term.Coefficient != 0)]);
    }

    public bool Equals(Polynomial? other) => other is not null && other.Terms.SequenceEqual(Terms);

    public override bool Equals(object? obj) => Equals(obj as Polynomial);

    public override int GetHashCode() => Terms.Aggregate(0, HashCode.Combine);

    /// <summary>
    /// The terms added first, in normal order, then those subtracted: `n + 3`, `64 - n`, `2 * w * h`; a negative number
    /// alone keeps its sign.
    /// </summary>
    public override string ToString()
    {
        if (Constant is { } number)
        {
            return number.ToString(CultureInfo.InvariantCulture);
        }

        var added = Terms.Where(term => term.Coefficient > 0).Select(term => term.ToString());
        var subtracted = Terms.Where(term => term.Coefficient < 0).Select(term => (term with { Coefficient = -term.Coefficient }).ToString());
        var text = new StringBuilder(string.Join($" {Syntax.Plus} ", added));
        foreach (var term in subtracted)
        {
            if (text.Length == 0)
            {
                text.Append(Syntax.Minus);
            }
            else
            {
                text.Append($" {Syntax.Minus} ");
            }

            text.Append(term);
        }

        return text.ToString();
    }
}

/// <summary>One term of a <see cref="Polynomial"/>: a coefficient times each of its factors, each a value parameter.</summary>
public sealed record Monomial(BigInteger Coefficient, IReadOnlyList<TypeParameter> Factors)
{
    /// <summary>
    /// The order of two value parameters, total over every function's and record's: by their place among their owner's,
    /// then by name, then by where their owner is declared, so two of one name and place but of two owners stay two.
    /// </summary>
    public static int Compare(TypeParameter one, TypeParameter other)
    {
        if (one.Index != other.Index)
        {
            return one.Index.CompareTo(other.Index);
        }

        var named = string.CompareOrdinal(one.Name, other.Name);
        if (named != 0)
        {
            return named;
        }

        var mine = one.Owner.Span;
        var theirs = other.Owner.Span;
        if (mine.File.Order != theirs.File.Order)
        {
            return mine.File.Order.CompareTo(theirs.File.Order);
        }

        return mine.Span.Start.CompareTo(theirs.Span.Start);
    }

    /// <summary>The order of two terms by their factors alone: the higher degree first, then factor by factor.</summary>
    public static int Order(Monomial one, Monomial other)
    {
        if (one.Factors.Count != other.Factors.Count)
        {
            return other.Factors.Count.CompareTo(one.Factors.Count);
        }

        foreach (var (mine, theirs) in one.Factors.Zip(other.Factors))
        {
            var order = Compare(mine, theirs);
            if (order != 0)
            {
                return order;
            }
        }

        return 0;
    }

    /// <summary>This term with its factors in order.</summary>
    public Monomial Sorted()
    {
        var factors = Factors.ToList();
        factors.Sort(Compare);
        return this with { Factors = factors };
    }

    public bool Equals(Monomial? other) => other is not null && other.Coefficient == Coefficient && other.Factors.SequenceEqual(Factors);

    public override int GetHashCode() => Factors.Aggregate(Coefficient.GetHashCode(), HashCode.Combine);

    /// <summary>`2 * w * h`; a coefficient of 1 is left out, and a term without factors is its number.</summary>
    public override string ToString()
    {
        var names = Factors.Select(factor => factor.Name);
        if (Factors.Count == 0 || Coefficient != 1)
        {
            names = names.Prepend(Coefficient.ToString(CultureInfo.InvariantCulture));
        }

        return string.Join($" {Syntax.Times} ", names);
    }
}
