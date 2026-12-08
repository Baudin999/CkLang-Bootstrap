namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// `n + m`, `w * h` or `64 - n` of `List&lt;T, 64 - n&gt;`: a number a type takes, computed from value parameters and
/// numbers by `+`, `*` and `-`, of the integer type <see cref="Kind"/> the value parameter it stands for declares. Sizes
/// are natural numbers, and the arithmetic over them is a commutative semiring: a sum and a product always stand, and a
/// subtraction stands only where what it takes away is at most what it takes it from. Each subtraction the proofs
/// cannot show holds yet is one of <see cref="Subtractions"/>, which each instance holds to. There is no division.
/// Two size expressions are one when their <see cref="Value"/>s reduce to one polynomial, so `b + a` is `a + b`. Once
/// every value parameter is pinned it is the number it reduces to, a <see cref="ValueArgument"/>; one that falls below
/// zero or past its kind names no value parameter and is <see cref="Outside"/>, which the checker refuses where it
/// stands.
/// </summary>
public sealed record ComputedSize : CkType
{
    private ComputedSize(Polynomial value, IReadOnlyList<Subtraction> subtractions, IntegerType kind)
    {
        Value = value;
        Subtractions = subtractions;
        Kind = kind;
    }

    /// <summary>The polynomial it reduces to.</summary>
    public Polynomial Value { get; }

    /// <summary>Each subtraction it takes that must not fall below zero, and that no proof shows holds yet.</summary>
    public IReadOnlyList<Subtraction> Subtractions { get; }

    /// <summary>The integer type the number is of, which must hold it.</summary>
    public IntegerType Kind { get; }

    /// <summary>Each value parameter it names, in its polynomial or in a subtraction it takes, once, in order.</summary>
    public IReadOnlyList<TypeParameter> Parameters
    {
        get
        {
            var named = Subtractions.SelectMany(subtraction => subtraction.Minuend.Plus(subtraction.Subtrahend).Parameters);
            var all = Value.Parameters.Concat(named).Distinct().ToList();
            all.Sort(Monomial.Compare);
            return all;
        }
    }

    /// <summary>The first subtraction that falls below zero; null when none does.</summary>
    public Subtraction? Below => Subtractions.FirstOrDefault(subtraction => subtraction.Below);

    /// <summary>Whether every value parameter is pinned and the number it reduces to is past what <see cref="Kind"/> holds.</summary>
    public bool Past => Below is null && Value.Constant is { } number && !Kind.Holds(number);

    /// <summary>Whether no instance holds it: a subtraction falls below zero, or the number it reduces to is past its kind.</summary>
    public bool Outside => Below is not null || Past;

    /// <summary>
    /// The number of <paramref name="kind"/> that <paramref name="value"/> reduces to, subject to
    /// <paramref name="subtractions"/>: a number its kind holds is that number, and one value parameter alone that value
    /// parameter, once every subtraction is shown to hold.
    /// </summary>
    public static CkType Of(Polynomial value, IEnumerable<Subtraction> subtractions, IntegerType kind)
    {
        var open = subtractions.Where(subtraction => !subtraction.Holds).Distinct().ToList();
        if (open.Count == 0 && value.Constant is { } number && kind.Holds(number))
        {
            return new ValueArgument(number);
        }

        if (open.Count == 0 && value.Parameter is { } parameter)
        {
            return parameter;
        }

        return new ComputedSize(value, open, kind);
    }

    /// <summary>`left + right`, of <paramref name="kind"/>; each is a number a type takes.</summary>
    public static CkType Sum(CkType left, CkType right, IntegerType kind)
    {
        var (one, other) = (Read(left), Read(right));
        return Of(one.Value.Plus(other.Value), [.. one.Subtractions, .. other.Subtractions], kind);
    }

    /// <summary>`left * right`, of <paramref name="kind"/>; each is a number a type takes.</summary>
    public static CkType Product(CkType left, CkType right, IntegerType kind)
    {
        var (one, other) = (Read(left), Read(right));
        return Of(one.Value.Times(other.Value), [.. one.Subtractions, .. other.Subtractions], kind);
    }

    /// <summary>`left - right`, of <paramref name="kind"/>, which stands where right is at most left; each is a number a type takes.</summary>
    public static CkType Difference(CkType left, CkType right, IntegerType kind)
    {
        var (one, other) = (Read(left), Read(right));
        var taken = new Subtraction(one.Value, other.Value);
        return Of(one.Value.Minus(other.Value), [.. one.Subtractions, .. other.Subtractions, taken], kind);
    }

    /// <summary>
    /// <paramref name="number"/>, a number a type takes, as a polynomial and the subtractions it is subject to: a number,
    /// a value parameter, or a size expression.
    /// </summary>
    public static (Polynomial Value, IReadOnlyList<Subtraction> Subtractions) Read(CkType number) => number switch
    {
        ValueArgument argument => (Polynomial.Number(argument.Value), []),
        TypeParameter { Value: not null } parameter => (Polynomial.Of(parameter), []),
        ComputedSize expression => (expression.Value, expression.Subtractions),
        _ => throw new InvalidOperationException($"compiler bug: `{number}` is no number, and size arithmetic computes numbers alone"),
    };

    /// <summary>This expression with each value parameter replaced by the number <paramref name="replace"/> gives for it.</summary>
    public CkType Over(Func<TypeParameter, CkType> replace)
    {
        var subtractions = new List<Subtraction>();
        Polynomial Replaced(TypeParameter parameter)
        {
            var (value, subject) = Read(replace(parameter));
            subtractions.AddRange(subject);
            return value;
        }

        var value = Value.Over(Replaced);
        foreach (var subtraction in Subtractions)
        {
            subtractions.Add(new Subtraction(subtraction.Minuend.Over(Replaced), subtraction.Subtrahend.Over(Replaced)));
        }

        return Of(value, subtractions, Kind);
    }

    public bool Equals(ComputedSize? other) => other is not null && other.Value.Equals(Value) && other.Kind == Kind;

    public override int GetHashCode() => HashCode.Combine(Value, Kind);

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitSize(this);

    public override string ToString() => Value.ToString();
}

/// <summary>
/// The subtraction `Minuend - Subtrahend` a size expression takes, which stands only where the subtrahend is at most the
/// minuend: sizes are natural numbers.
/// </summary>
public sealed record Subtraction(Polynomial Minuend, Polynomial Subtrahend)
{
    /// <summary>What the subtraction leaves, the difference.</summary>
    public Polynomial Difference => Minuend.Minus(Subtrahend);

    /// <summary>Whether it holds whatever its value parameters stand for, as `(n + 3) - 3` does.</summary>
    public bool Holds => Difference.Natural;

    /// <summary>Whether it is known to fall below zero, as `64 - 70` does.</summary>
    public bool Below => Difference.Constant is { } difference && difference < 0;

    /// <summary>`64 - 70`, or `64 - (n + 3)` when what it takes away has more than one term.</summary>
    public override string ToString() =>
        Subtrahend.Terms.Count > 1 ? $"{Minuend} - ({Subtrahend})" : $"{Minuend} - {Subtrahend}";
}
