using System.Numerics;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The one place the compiler knows the stdlib's `Decimal` by name, and that a `Decimal&lt;places&gt;` counts units of
/// 10^-places in its representation: a fractional literal takes it, in a `Decimal` slot or with no slot at all. Literal
/// claims, by which a type claims its own literal syntax in CkLang, will take this over. Everything else a decimal does
/// the stdlib declares: the type in Types.ck and its operators in Prelude.ck.
/// </summary>
public sealed class DecimalLiterals(TypeResolver resolver, ErrorSink sink)
{
    /// <summary>The name of the stdlib's exact fractional number.</summary>
    private const string DecimalName = "Decimal";

    /// <summary>The places <paramref name="type"/> counts when it is the stdlib's `Decimal` at a number of places; else null.</summary>
    public int? Places(CkType? type) =>
        type is DistinctType { Arguments: [ValueArgument { Value: var places }] } named && named.Declaration == resolver.Stdlib.Distinct(DecimalName)
            ? (int)places
            : null;

    /// <summary>
    /// The `Decimal` <paramref name="literal"/> takes with no slot to give it a type: as many places as it writes
    /// digits after its point, so `0.15` is a `Decimal&lt;2&gt;` and `2.` a `Decimal&lt;0&gt;`.
    /// </summary>
    public DistinctType Unplaced(HirFraction literal) =>
        resolver.Stdlib.Distinct(DecimalName) is { } declared ? resolver.Distinct(declared, [new ValueArgument(FractionLiterals.Places(literal.Literal))])
        : throw Refuse.At(sink, literal.Span, $"`{Spans.Text(literal.Span)}` is a fractional literal, a `{DecimalName}`, which no stdlib unit declares",
            $"Declare `{DecimalName}` in Types.ck, or write the literal where a float type is expected, as in `let x: f64 = 2.5`.", ErrorCodes.UnknownType);

    /// <summary>
    /// The count of units <paramref name="literal"/> writes in <paramref name="type"/>, a `Decimal`, which its
    /// representation must hold: a literal of fewer places pads, so `0.5` in a `Decimal&lt;2&gt;` is 50, and one of more
    /// is refused, since `::&lt;T&gt;` and a literal lose nothing.
    /// </summary>
    public Int128 Units(HirFraction literal, DistinctType type)
    {
        var places = Places(type) ?? throw new InvalidOperationException($"compiler bug: `{type}` is no `{DecimalName}` for a literal to count units of");
        var written = FractionLiterals.Places(literal.Literal);
        if (written > places)
        {
            throw Refuse.At(sink, literal.Span,
                $"`{Spans.Text(literal.Span)}` writes {Plural.Of(written, "place")} after its point, and `{type}` holds {Plural.Of(places, "place")}",
                $"Write at most {places} digits after the point, or take a `{DecimalName}<{written}>`; a literal is never rounded.", ErrorCodes.PastItsPlaces);
        }

        var units = FractionLiterals.Units(literal.Literal, places);
        return KnownValues.FitExact(literal.Sign is null ? units : BigInteger.Negate(units), Representation(type, literal.Span), literal.Span, sink);
    }

    /// <summary>The integer type whose units <paramref name="type"/> counts, which the stdlib declares it over.</summary>
    private IntegerType Representation(DistinctType type, HirSpan at) =>
        type.Representation as IntegerType ?? throw Refuse.At(sink, at, $"the stdlib's `{type}` is over `{type.Representation}`, which counts no units",
            $"Declare `{DecimalName}` over an integer type in Types.ck, as `newtype {DecimalName}<places: Size> = i64`.", ErrorCodes.UnknownType);
}
