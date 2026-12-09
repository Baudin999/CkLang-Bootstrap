using System.Globalization;
using System.Numerics;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What a decimal body reads into: the stdlib's <see cref="StdlibDecimal"/>, CkLang's exact fractional number. A
/// fractional literal with no marker is one, in a `Decimal` slot or with no slot at all, and so is the body of a marked
/// literal whose claim takes a `Decimal`, as `12.99` of `$12.99`, an integer body, `12` of `$12`, at 0 places. A
/// `Decimal` is the type a body is read into, so it claims no door of its own: a door would take the very `Decimal` it
/// answers, and every rule here, the places counted, the padding and the float a slot may ask for instead, would stay.
/// </summary>
public sealed class DecimalLiterals(StdlibDecimal decimals, TypeResolver resolver, ErrorSink sink)
{
    /// <summary>The places <paramref name="type"/> counts when it is the stdlib's `Decimal` at a number of places; else null.</summary>
    public int? Places(CkType? type) => (int?)decimals.Places(type);

    /// <summary>
    /// The `Decimal` <paramref name="body"/>, written at <paramref name="at"/>, takes with no slot to give it a type: as
    /// many places as it writes digits after its point, so `0.15` is a `Decimal&lt;places: 2&gt;`, `2.` a
    /// `Decimal&lt;places: 0&gt;`, and so is an integer body, `12`.
    /// </summary>
    public DistinctType Unplaced(Token body, HirSpan at) =>
        decimals.Declared is { } declared ? resolver.Distinct(declared, [new ValueArgument(FractionLiterals.Places(body))])
        : throw Refuse.At(sink, at, $"`{Spans.Text(at)}` writes a decimal body, a `{StdlibDecimal.Name}`, which no stdlib unit declares",
            $"Declare `{StdlibDecimal.Name}` in Types.ck, or write the literal where a float type is expected, as in `let x: f64 = 2.5`.", ErrorCodes.UnknownType);

    /// <summary>
    /// The count of units <paramref name="body"/>, negative after <paramref name="sign"/>, written at
    /// <paramref name="at"/>, writes in <paramref name="type"/>, a `Decimal`, which its representation must hold: a body
    /// of fewer places pads, so `0.5` in a `Decimal&lt;places: 2&gt;` is 50, and one of more is refused, since
    /// `::&lt;T&gt;` and a literal lose nothing.
    /// </summary>
    public Int128 Units(Token? sign, Token body, HirSpan at, DistinctType type)
    {
        var places = Places(type) ?? throw new InvalidOperationException($"compiler bug: `{type}` is no `{StdlibDecimal.Name}` for a literal to count units of");
        var written = FractionLiterals.Places(body);
        if (written > places)
        {
            throw Refuse.At(sink, at,
                $"`{Spans.Text(at)}` writes {Plural.Of(written, "place")} after its point, and `{type}` holds {Plural.Of(places, "place")}",
                $"Write at most {places} digits after the point, or take a `{TypeSpelling.Applied(type.Name, type.Parts, [written.ToString(CultureInfo.InvariantCulture)])}`; a literal is never rounded.",
                ErrorCodes.PastItsPlaces);
        }

        var units = FractionLiterals.Units(body, places);
        return KnownValues.FitExact(sign is null ? units : BigInteger.Negate(units), Representation(type, at), at, sink);
    }

    /// <summary>The integer type whose units <paramref name="type"/> counts, which the stdlib declares it over.</summary>
    private IntegerType Representation(DistinctType type, HirSpan at) =>
        type.Representation as IntegerType ?? throw Refuse.At(sink, at, $"the stdlib's `{type}` is over `{type.Representation}`, which counts no units",
            $"Declare `{StdlibDecimal.Name}` over an integer type in Types.ck, as `newtype {StdlibDecimal.Name}<places: Size> = i64`.", ErrorCodes.UnknownType);
}
