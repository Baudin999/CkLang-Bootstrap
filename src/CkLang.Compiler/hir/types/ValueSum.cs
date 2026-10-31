using System.Globalization;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// `a + b` of `Decimal&lt;a + b&gt;`: a number a type takes, the sum of value parameters, <see cref="Terms"/>, and of
/// the numbers instances pinned some of them to, <see cref="Constant"/>, of the integer type <see cref="Kind"/> the
/// value parameter it stands for declares. A sum is computed, never matched: no call pins a value parameter through
/// it. Once every term is pinned it is the number it adds up to, a <see cref="ValueArgument"/>, when its kind holds
/// that number; a sum past its kind keeps no term, <see cref="Past"/>, and the checker refuses it where it stands. Its
/// terms are held in one order, so `b + a` is `a + b`.
/// </summary>
public sealed record ValueSum : CkType
{
    private ValueSum(IReadOnlyList<TypeParameter> terms, Int128 constant, IntegerType kind)
    {
        Terms = terms;
        Constant = constant;
        Kind = kind;
    }

    /// <summary>The value parameters not pinned yet, each as often as the sum adds it.</summary>
    public IReadOnlyList<TypeParameter> Terms { get; }

    /// <summary>The numbers the pinned terms stand for, added.</summary>
    public Int128 Constant { get; }

    /// <summary>The integer type the number is of, which must hold it.</summary>
    public IntegerType Kind { get; }

    /// <summary>Whether every term is pinned and the number they add up to is past what <see cref="Kind"/> holds.</summary>
    public bool Past => Terms.Count == 0;

    /// <summary>
    /// The number of <paramref name="kind"/> that <paramref name="parts"/> add up to: each a value parameter, a number,
    /// or a sum, whose terms and number it adds. A number its kind holds is that number, and one term alone that term.
    /// </summary>
    public static CkType Of(IEnumerable<CkType> parts, IntegerType kind)
    {
        var terms = new List<TypeParameter>();
        Int128 constant = 0;
        foreach (var part in parts)
        {
            switch (part)
            {
                case TypeParameter { Value: not null } parameter:
                    terms.Add(parameter);
                    break;
                case ValueArgument value:
                    constant += value.Value;
                    break;
                case ValueSum sum:
                    terms.AddRange(sum.Terms);
                    constant += sum.Constant;
                    break;
                default:
                    throw new InvalidOperationException($"compiler bug: `{part}` is no number, and a sum adds numbers alone");
            }
        }

        terms.Sort((one, other) => one.Index != other.Index ? one.Index.CompareTo(other.Index) : string.CompareOrdinal(one.Name, other.Name));
        return terms switch
        {
            [] when kind.Holds(constant) => new ValueArgument(constant),
            [var only] when constant == 0 => only,
            _ => new ValueSum(terms, constant, kind),
        };
    }

    public bool Equals(ValueSum? other) =>
        other is not null && other.Terms.SequenceEqual(Terms) && other.Constant == Constant && other.Kind == Kind;

    public override int GetHashCode() => Terms.Aggregate(HashCode.Combine(Constant, Kind), HashCode.Combine);

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitSum(this);

    public override string ToString() =>
        string.Join(" + ", Terms.Select(term => term.Name).Concat(Constant != 0 || Past ? [Constant.ToString(CultureInfo.InvariantCulture)] : []));
}
