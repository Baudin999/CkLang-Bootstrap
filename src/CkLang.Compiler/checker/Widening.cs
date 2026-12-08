using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Why a value of one type does not convert into another: what the refusal says, the help that mends it, null where
/// the one who words it knows the help better, and its error code.
/// </summary>
public sealed record Refusal(string Message, string? Help, string Code);

/// <summary>
/// The one rule by which a value of one type converts into another and loses nothing, which the checker holds `::&lt;T&gt;`
/// to and the lowering follows part by part. A number converts into an integer or a float type that holds every value
/// of it exactly: i16 into i64, i16 and f32 into f32 and f64. Any other pair of number types loses information one way,
/// as a float into an integer, f64 into f32 or i32 into f32, so a named conversion says how it rounds. A union converts
/// into a union by its sides: a side that is a side of the target stays it, and any other goes to the one side of the
/// target it converts into, so `String&lt;3&gt; or Int` converts into `String&lt;8&gt; or Int`; a side that converts into
/// two sides of the target has no one place there, and a side that converts into none would be lost. A value that is no
/// union converts into a union as the one side it is. A list, a string among them, takes a bound at least its own, and
/// its elements follow this rule. A record converts field by field, a data type variant by variant and field by field,
/// and a newtype by its representation, into another instance of its type. Two instances whose every part is the same
/// type differ in a number no part holds, which says what the value means, so they do not convert. The places of a
/// `Decimal` are the one such number the language defines: its units are counted exactly in those places, so a
/// `Decimal&lt;p&gt;` converts into a `Decimal&lt;q&gt;` where q is at least p, its units rescaled by 10^(q - p).
/// </summary>
public sealed class Widening(RecordSet records, StdlibDecimal decimals)
{
    /// <summary>The help of a coercion that would lose information.</summary>
    public const string LossyHelp =
        "`::<T>` converts only where every value is kept exactly; a conversion that rounds is a named function, which says how it rounds.";

    /// <summary>Whether a value of <paramref name="from"/> converts into <paramref name="into"/> and loses nothing.</summary>
    public bool Fits(CkType from, CkType into) => Unfit(from, into, null, string.Empty) is null;

    /// <summary>
    /// The side of <paramref name="union"/> that <paramref name="side"/>, a side of the union it converts from, goes to.
    /// The checker let the coercion through, so there is one.
    /// </summary>
    public CkType SideOf(UnionType union, CkType side) => Targets(union, side, null, string.Empty).Single();

    /// <summary>
    /// The sides of <paramref name="union"/> that <paramref name="side"/> converts into: the same side alone where the
    /// union has it, else every side it fits. One is its place; none would lose it, and two leave it no one place.
    /// </summary>
    private List<CkType> Targets(UnionType union, CkType side, string? field, string converted)
    {
        if (union.Sides.Contains(side))
        {
            return [side];
        }

        return [.. union.Sides.Where(target => Unfit(side, target, field, converted) is null)];
    }

    /// <summary>
    /// Whether <paramref name="from"/> and <paramref name="into"/> are two `Decimal`s of other places, which convert by
    /// rescaling their units: a count of units of 10^-places, exact in the places it has.
    /// </summary>
    public bool Rescales(CkType from, CkType into)
    {
        if (from == into)
        {
            return false;
        }

        return decimals.Is(from) && decimals.Is(into);
    }

    /// <summary>
    /// The two `Decimal`s whose units a value of <paramref name="from"/> rescales from and into as it converts into
    /// <paramref name="into"/>, a value that is one word: the two themselves, or the representations of two instances of
    /// one newtype, which converts by its representation, as `Price&lt;1&gt;` of `newtype Price&lt;p: Size&gt; =
    /// Decimal&lt;p&gt;` does into `Price&lt;3&gt;`. Null where the conversion rescales nothing.
    /// </summary>
    public (DistinctType From, DistinctType Into)? Rescaling(CkType from, CkType into)
    {
        if (Rescales(from, into))
        {
            return ((DistinctType)from, (DistinctType)into);
        }

        if (from is DistinctType newtype && into is DistinctType wider && Instances(newtype, wider))
        {
            return Rescaling(newtype.Representation, wider.Representation);
        }

        return null;
    }

    /// <summary>
    /// The factor 10^(q - p) by which the units of <paramref name="from"/>, a `Decimal&lt;p&gt;`, become those of
    /// <paramref name="into"/>, a `Decimal&lt;q&gt;`, q at least p, or one more than its units hold where the factor
    /// passes them; null where a place count is a parameter, which only an instance of the function knows.
    /// </summary>
    public static Int128? Rescale(DistinctType from, DistinctType into)
    {
        if (from.Representation is not IntegerType units)
        {
            return null;
        }

        return StdlibDecimal.Factor(from, into, units.Max);
    }

    /// <summary>
    /// Why <paramref name="from"/> does not convert into <paramref name="into"/>, null where it does. <paramref name="field"/>
    /// names the part <paramref name="from"/> is, null for the value itself; a refusal names it. <paramref name="converted"/>
    /// is the value as written, which a help names.
    /// </summary>
    public Refusal? Unfit(CkType from, CkType into, string? field, string converted)
    {
        if (from == into)
        {
            return null;
        }

        if (from is ListType list && into is ListType wider)
        {
            return Rebound(list, wider, field, converted);
        }

        if (from is IntegerType or FloatType && into is IntegerType or FloatType)
        {
            return Number(from, into, field);
        }

        if (into is UnionType union)
        {
            return Joined(from, union, field, converted);
        }

        if (Rescales(from, into))
        {
            return Rescaled((DistinctType)from, (DistinctType)into, field);
        }

        if (!Instances(from, into))
        {
            return Unconverted(from, into, field);
        }

        var parts = Parts(from, into);
        if (parts.All(part => part.From == part.Into))
        {
            return new Refusal($"{Named(field)} {from}, which does not convert into {into}: no part of it holds the number they differ in",
                "A number no field and no list holds says what the value means, so `::<T>` keeps it; a named conversion says how the value changes.",
                ErrorCodes.Mismatch);
        }

        foreach (var part in parts)
        {
            if (Unfit(part.From, part.Into, Path(field, part.Name), converted) is { } refusal)
            {
                return refusal;
            }
        }

        return null;
    }

    /// <summary>
    /// A value of <paramref name="from"/>, the part <paramref name="field"/> names, that converts into
    /// <paramref name="into"/> by no rule. The help is null for the value itself, which the checker words as the value
    /// is written.
    /// </summary>
    private static Refusal Unconverted(CkType from, CkType into, string? field)
    {
        var message = $"{Named(field)} {from}, which does not convert into {into}";
        if (field is null)
        {
            return new Refusal(message, null, ErrorCodes.Mismatch);
        }

        return new Refusal(message, "A part converts as a value does: into a number type or a union that holds all of it, or into another instance of its type.",
            ErrorCodes.Mismatch);
    }

    /// <summary>
    /// A number of <paramref name="from"/>, the part <paramref name="field"/> names, converts into the number type
    /// <paramref name="into"/> when that type holds its every value exactly; else it is refused as lossy.
    /// </summary>
    private static Refusal? Number(CkType from, CkType into, string? field)
    {
        if (into is FloatType real && real.HoldsAll(from))
        {
            return null;
        }

        if (from is IntegerType part && into is IntegerType whole && whole.HoldsAll(part))
        {
            return null;
        }

        var lost = (from, into) switch
        {
            (IntegerType wide, FloatType holder) =>
                $"{into} holds every integer exactly only within 2^{holder.Format.Precision} of zero, and {from} reaches {wide.Max}",
            (FloatType wider, FloatType narrower) =>
                $"{into} holds {narrower.Format.Precision} significant bits and a narrower range, where {from} holds {wider.Format.Precision}",
            (IntegerType wide, IntegerType narrow) =>
                $"{into} holds {narrow.Min} to {narrow.Max}, and {from} holds {wide.Min} to {wide.Max}",
            _ => "an integer holds no fraction, no NaN and no infinity",
        };
        return new Refusal($"{Named(field)} {from}, which `::<{into.Source}>` does not convert: {lost}", LossyHelp, ErrorCodes.LossyCoercion);
    }

    /// <summary>
    /// A `Decimal&lt;p&gt;` converts into a `Decimal&lt;q&gt;` when q is at least p: every value it holds is a value the
    /// larger places hold, 1.5 as 1.500, so its units, 15, become 1500. Its places are in the type, so a rescale whose
    /// factor passes what its units' own type holds is refused: only 0 would keep its place. A `Decimal` of fewer places
    /// rounds, which a named conversion says.
    /// </summary>
    private static Refusal? Rescaled(DistinctType from, DistinctType into, string? field)
    {
        if (!ValueArgument.Holds(into.Arguments[0], from.Arguments[0]))
        {
            return new Refusal($"{Named(field)} {from}, which does not convert into {into}: {into} has fewer places than {from}", LossyHelp,
                ErrorCodes.LossyCoercion);
        }

        if (Rescale(from, into) is { } factor && from.Representation is IntegerType units && factor > units.Max)
        {
            return new Refusal($"{Named(field)} {from}, which does not convert into {into}: the units of {from} would be multiplied by more than {from.Representation} holds",
                "Only 0 would keep its place; take a `Decimal` of fewer places, or hold the units in a wider type.", ErrorCodes.RescalePastItsType);
        }

        return null;
    }

    /// <summary>
    /// Whether a value of <paramref name="from"/>, the part <paramref name="field"/> names, converts into
    /// <paramref name="union"/> and loses nothing. Each side of it, or the value itself when it is no union, goes to a
    /// side of <paramref name="union"/>: the same side where the union has it, else the one side it converts into. A
    /// side that converts into two is refused as ambiguous, and a side that converts into none would be lost.
    /// </summary>
    private Refusal? Joined(CkType from, UnionType union, string? field, string converted)
    {
        var sides = from is UnionType smaller ? smaller.Sides : [from];
        var lost = new List<CkType>();
        foreach (var side in sides)
        {
            var targets = Targets(union, side, field, converted);
            if (targets.Count > 1)
            {
                return Ambiguous(from, side, targets, union, field);
            }

            if (targets.Count == 0)
            {
                lost.Add(side);
            }
        }

        if (lost.Count == 0)
        {
            return null;
        }

        if (from is not UnionType)
        {
            return Unconverted(from, union, field);
        }

        return new Refusal($"{Named(field)} `{from}`, and `{union}` has no side {string.Join(", ", lost)}, which `::<T>` would lose",
            "A coercion loses nothing; match the union and answer each side as the larger union holds it.", ErrorCodes.Mismatch);
    }

    /// <summary>The refusal of <paramref name="side"/>, a side of <paramref name="from"/>, which converts into each of <paramref name="targets"/> of <paramref name="union"/> and so has no one place there.</summary>
    private static Refusal Ambiguous(CkType from, CkType side, List<CkType> targets, UnionType union, string? field)
    {
        var both = string.Join(" and ", targets.Select(target => $"`{target}`"));
        var help = "A side takes one place in the larger union; write the conversion of that side by hand, or name the union without one of them.";
        if (from is UnionType)
        {
            return new Refusal($"{Named(field)} `{from}`, whose side `{side}` converts into {both}, both sides of `{union}`", help, ErrorCodes.UnionSideAmbiguous);
        }

        return new Refusal($"{Named(field)} `{from}`, which converts into {both}, both sides of `{union}`", help, ErrorCodes.UnionSideAmbiguous);
    }

    /// <summary>
    /// Whether <paramref name="from"/> and <paramref name="into"/> are two instances of one record, one data type or one
    /// newtype, which may differ in the numbers they take.
    /// </summary>
    private static bool Instances(CkType from, CkType into) => (from, into) switch
    {
        (RecordType { Union: null } record, RecordType { Union: null } wider) => record.Declared == wider.Declared,
        (DataType data, DataType wider) => data.Declared == wider.Declared,
        (DistinctType newtype, DistinctType wider) => newtype.Name == wider.Name,
        _ => false,
    };

    /// <summary>
    /// The parts of <paramref name="from"/> beside those of <paramref name="into"/>, another instance of the same record,
    /// data type or newtype: each field of a record, each field of each variant of a data type, named through its
    /// variant, and the representation of a newtype, which has no name of its own.
    /// </summary>
    private List<(string Name, CkType From, CkType Into)> Parts(CkType from, CkType into)
    {
        var parts = new List<(string Name, CkType From, CkType Into)>();
        if (from is DistinctType newtype && into is DistinctType wider)
        {
            parts.Add((string.Empty, newtype.Representation, wider.Representation));
            return parts;
        }

        if (records.DataOf(from) is { } data && records.DataOf(into) is { } widerData)
        {
            foreach (var (variant, widerVariant) in data.Variants.Zip(widerData.Variants))
            {
                AddFields(parts, variant, widerVariant, $"{variant.Name}.");
            }

            return parts;
        }

        AddFields(parts, records.Find((RecordType)from), records.Find((RecordType)into), string.Empty);
        return parts;
    }

    /// <summary>Each field of <paramref name="record"/> beside the same field of <paramref name="wider"/>, named after <paramref name="prefix"/>, added to <paramref name="parts"/>.</summary>
    private static void AddFields(List<(string Name, CkType From, CkType Into)> parts, CheckedRecord record, CheckedRecord wider, string prefix)
    {
        foreach (var (field, widerField) in record.Fields.Zip(wider.Fields))
        {
            parts.Add(($"{prefix}{field.Name}", field.Type, widerField.Type));
        }
    }

    /// <summary>
    /// The name of the part <paramref name="part"/> names inside the part <paramref name="field"/> names, null for the
    /// value itself. A newtype's representation has no name, so it is named as the newtype is.
    /// </summary>
    private static string? Path(string? field, string part)
    {
        if (part.Length == 0)
        {
            return field;
        }

        if (field is null)
        {
            return part;
        }

        return $"{field}.{part}";
    }

    /// <summary>How a refusal opens on the part <paramref name="field"/> names, or on the value itself when it is null.</summary>
    private static string Named(string? field) => field is null ? "this is" : $"the part `{field}` is";

    /// <summary>
    /// A list or a string, the value itself or the part <paramref name="field"/> names, converts into another bound when
    /// it loses nothing: the bound of <paramref name="into"/> is at least the bound of <paramref name="from"/>, and its
    /// elements, each the part `[i]` of it, follow the rule. A smaller bound would drop slots, which only a named
    /// conversion does.
    /// </summary>
    private Refusal? Rebound(ListType from, ListType into, string? field, string converted)
    {
        if (ValueArgument.Holds(into.Capacity!, from.Capacity!))
        {
            return Unfit(from.Element, into.Element, $"{field}[i]", converted);
        }

        var holder = field is null ? $"this {from}" : $"the part `{field}`, a {from},";
        var message = from.Known is not null && into.Known is not null
            ? $"{holder} has {from.Capacity} slots, more than the {into.Capacity} of {into}"
            : $"{holder} has {from.Capacity} slots, which the {into.Capacity} of {into} holds only in the instances where {into.Capacity} is at least {from.Capacity}";
        var help = field is null
            ? $"`::<T>` loses nothing; keep what fits with the named conversion `slice`, as `{converted}.slice(0, {into.Capacity})`."
            : $"`::<T>` loses nothing; keep what fits of `{field}` with the named conversion `slice` before the coercion.";
        return new Refusal(message, help, ErrorCodes.OverMeasure);
    }
}
