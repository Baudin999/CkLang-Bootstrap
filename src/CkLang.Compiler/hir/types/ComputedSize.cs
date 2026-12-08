using System.Numerics;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// `n + m`, `w * h` or `64 - n` of `List&lt;T, 64 - n&gt;`: a number a type takes, computed from value parameters and
/// numbers by `+`, `*` and `-`, of the integer type <see cref="Kind"/> the value parameter it stands for declares. Sizes
/// are natural numbers, and the arithmetic over them is a commutative semiring with a subtraction that stands only where
/// what it takes away is at most what it takes it from. The type is its polynomial alone, so `b + a` is `a + b` and
/// `n - 3 + 3` is `n`: a subtraction is no part of it but an obligation of the declaration that writes it, which the
/// checker holds where each instance of the declaration is made. Once every value parameter is pinned it is the number
/// it reduces to, a <see cref="ValueArgument"/>; one that reduces to a number its kind does not hold is
/// <see cref="Outside"/>, which the checker refuses where it stands.
/// </summary>
public sealed record ComputedSize : CkType
{
    private ComputedSize(Polynomial value, IntegerType kind)
    {
        Value = value;
        Kind = kind;
    }

    /// <summary>The polynomial it reduces to.</summary>
    public Polynomial Value { get; }

    /// <summary>The integer type the number is of, which must hold it.</summary>
    public IntegerType Kind { get; }

    /// <summary>Each value parameter it names, once, in order.</summary>
    public IReadOnlyList<TypeParameter> Parameters => Value.Parameters;

    /// <summary>Whether every value parameter is pinned and the number it reduces to is one <see cref="Kind"/> does not hold.</summary>
    public bool Outside => Value.Constant is { } number && !Holds(Kind, number);

    /// <summary>Whether it is <see cref="Outside"/> below zero, where no size stands.</summary>
    public bool Below => Outside && Value.Constant < 0;

    /// <summary>
    /// The number of <paramref name="kind"/> that <paramref name="value"/> reduces to: a number its kind holds is that
    /// number, and one value parameter alone that value parameter.
    /// </summary>
    public static CkType Of(Polynomial value, IntegerType kind)
    {
        if (value.Constant is { } number && Holds(kind, number))
        {
            return new ValueArgument((Int128)number);
        }

        if (value.Parameter is { } parameter)
        {
            return parameter;
        }

        return new ComputedSize(value, kind);
    }

    /// <summary>
    /// <paramref name="number"/>, a number a type takes, as a polynomial: a number, a value parameter, or a size
    /// expression of an integer type; null for a type and a variant, which are no number.
    /// </summary>
    public static Polynomial? Read(CkType number) => number switch
    {
        ValueArgument { Variant: null } argument => Polynomial.Number(argument.Value),
        TypeParameter { Value: IntegerType } parameter => Polynomial.Of(parameter),
        ComputedSize expression => expression.Value,
        _ => null,
    };

    /// <summary><paramref name="number"/>, a number a type takes, as a polynomial; a type there is a compiler bug.</summary>
    public static Polynomial Required(CkType number) =>
        Read(number) ?? throw new InvalidOperationException($"compiler bug: `{number}` is no number, and size arithmetic computes numbers alone");

    /// <summary>This expression with each value parameter replaced by the number <paramref name="replace"/> gives for it.</summary>
    public CkType Over(Func<TypeParameter, CkType> replace)
    {
        var value = Value.Over(parameter => Required(replace(parameter)));
        return Of(value, Kind);
    }

    /// <summary>Whether <paramref name="kind"/> holds <paramref name="number"/>, of any size.</summary>
    private static bool Holds(IntegerType kind, BigInteger number) => number >= kind.Min && number <= kind.Max;

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitSize(this);

    protected override string Spelled(Func<CkType, string> part) => Value.ToString();
}
