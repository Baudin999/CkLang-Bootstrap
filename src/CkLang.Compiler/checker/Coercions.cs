using System.Globalization;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks what a written `::<T>` converts, and words the help of a mismatch that a conversion would mend. A value
/// converts within a class and loses nothing: integers the proofs show fit, numbers into types that hold them exactly,
/// unions into larger unions, lists into larger bounds, an instance of a type into another whose every part converts,
/// a newtype and its representation inside the package that declares it. Any conversion that rounds is a named
/// function, never a `::<T>`.
/// </summary>
public sealed class Coercions(CheckerState state, TypeChecker checker)
{
    /// <summary>The help of a coercion that would lose information.</summary>
    private const string LossyHelp =
        "`::<T>` converts only where every value is kept exactly; a conversion that rounds is a named function, which says how it rounds.";

    /// <summary>
    /// The text of <paramref name="expression"/> as the value a `::<T>` converts: in parentheses unless it is a name, a
    /// call, a field or an index read, a `::<T>`, or in parentheses already.
    /// </summary>
    internal static string Converted(HirExpression expression)
    {
        var text = Spans.Text(expression);
        return Places.Postfix(expression) || expression is HirCoercion || expression.Parens.Value is not null ? text : $"({text})";
    }

    /// <summary>
    /// A value meets a written `::<T>`. An integer narrows there, where the proofs show it fits, and a Char converts into
    /// an integer type as its leaf, an unsigned 32-bit integer, does, and into nothing else. A newtype converts from its
    /// representation and into it, so its every value has an exact value on the other side. An integer literal converts
    /// into a float type as the one value it writes. Every other value converts by <see cref="Fit"/>, the one rule its
    /// parts follow too. An expected literal takes the target type, or the representation of a newtype target, when it
    /// fits, as in <see cref="TypeChecker.Expect"/>.
    /// </summary>
    public void Coerce(HirExpression expression, CkType target)
    {
        var expected = target is DistinctType distinct ? distinct.Representation : target;
        var actual = checker.Fitted(expression, expected) ?? Refuse.Usable(expression.Accept(checker));
        if (DistinctType.Alike(actual, target))
        {
            RequirePackage(expression, actual, target);
            return;
        }

        if (target is CharType)
        {
            throw Refuse.At(state.Sink, expression, $"this is {actual}, and `::<Char>` converts nothing into a Char",
                "A char literal writes a Char, as in `'a'`. Whether an integer narrows into a Char is not decided yet.", ErrorCodes.CoercionIntoChar);
        }

        if (actual is IntegerType or CharType && target is IntegerType integer)
        {
            state.Known.Held(expression, integer, Spans.Written(expression));
            return;
        }

        if (actual is CharType)
        {
            throw Refuse.At(state.Sink, expression, $"this is {actual}, which does not convert into {target}",
                "A Char converts into an integer type, as `::<u32>` does.", ErrorCodes.Mismatch);
        }

        // A literal converts as the one value it writes: exactly, or refused.
        if (actual is IntegerType && target is FloatType real && expression is HirInteger literal && literal.Accept(state.Known) is { } value)
        {
            if (real.Format.Holds(value))
            {
                return;
            }

            throw Refuse.At(state.Sink, expression,
                $"`{Spans.Text(literal.Span)}` is no {real} exactly: the nearest {real} is {real.Format.Nearest(value).ToString(CultureInfo.InvariantCulture)}",
                LossyHelp, ErrorCodes.LossyCoercion);
        }

        Fit(expression, actual, target, null);
    }

    /// <summary>
    /// The one rule by which a value of <paramref name="from"/> converts into <paramref name="into"/> and loses nothing,
    /// which the value and each of its parts follow. A number converts into an integer or a float type that holds every
    /// value of it exactly: i16 into i64, i16 and f32 into f32 and f64. Any other pair of number types loses information
    /// one way, as a float into an integer, f64 into f32 or i32 into f32, so a named conversion says how it rounds. A
    /// value converts into a union that holds it as a side, and a union into a union that holds its every side. A list,
    /// a string among them, takes a bound at least its own, and its elements follow this rule. A record converts field
    /// by field, a data type variant by variant and field by field, and a newtype by its representation, into another
    /// instance of its type. Two instances whose every part is the same type differ in a number no part holds, which says
    /// what the value means, as the places of `Decimal&lt;p&gt;` do, so they do not convert. <paramref name="field"/>
    /// names the part <paramref name="from"/> is, null for the value itself; a refusal names it.
    /// </summary>
    private void Fit(HirExpression expression, CkType from, CkType into, string? field)
    {
        if (from == into)
        {
            return;
        }

        if (from is ListType list && into is ListType wider)
        {
            Rebound(expression, list, wider, field);
            return;
        }

        if (from is IntegerType or FloatType && into is IntegerType or FloatType)
        {
            Number(expression, from, into, field);
            return;
        }

        if (into is UnionType union && Joins(expression, from, union, field))
        {
            return;
        }

        if (!Instances(from, into))
        {
            throw Refuse.At(state.Sink, expression, $"{Named(field)} {from}, which does not convert into {into}", Unconverted(expression, from, into, field),
                ErrorCodes.Mismatch);
        }

        var parts = Parts(from, into);
        if (parts.All(part => part.From == part.Into))
        {
            throw Refuse.At(state.Sink, expression, $"{Named(field)} {from}, which does not convert into {into}: no part of it holds the number they differ in",
                "A number no field and no list holds says what the value means, so `::<T>` keeps it; a named conversion says how the value changes.",
                ErrorCodes.Mismatch);
        }

        foreach (var part in parts)
        {
            Fit(expression, part.From, part.Into, Path(field, part.Name));
        }
    }

    /// <summary>The help of a value of <paramref name="from"/>, the part <paramref name="field"/> names, that converts into <paramref name="into"/> by no rule.</summary>
    private string Unconverted(HirExpression expression, CkType from, CkType into, string? field)
    {
        if (field is not null)
        {
            return "A part converts as a value does: into a number type or a union that holds all of it, or into another instance of its type.";
        }

        return Represented(expression, from, into) ?? "A conversion stays within one class: integers, truth, text, lists, or one record.";
    }

    /// <summary>
    /// A number of <paramref name="from"/>, the part <paramref name="field"/> names, converts into the number type
    /// <paramref name="into"/> when that type holds its every value exactly; else it is refused as lossy.
    /// </summary>
    private void Number(HirExpression expression, CkType from, CkType into, string? field)
    {
        if (into is FloatType real && real.HoldsAll(from))
        {
            return;
        }

        if (from is IntegerType part && into is IntegerType whole && whole.HoldsAll(part))
        {
            return;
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
        throw Refuse.At(state.Sink, expression, $"{Named(field)} {from}, which `::<{into}>` does not convert: {lost}", LossyHelp, ErrorCodes.LossyCoercion);
    }

    /// <summary>
    /// Whether a value of <paramref name="from"/>, the part <paramref name="field"/> names, converts into
    /// <paramref name="union"/> and loses nothing: it is a value of one of its sides, or of a smaller union whose every
    /// side it holds, which takes the tag of its side there. A union that holds a side <paramref name="union"/> lacks
    /// would lose it, so it is refused.
    /// </summary>
    private bool Joins(HirExpression expression, CkType from, UnionType union, string? field)
    {
        if (from is not UnionType smaller)
        {
            return union.Sides.Contains(from);
        }

        if (union.Holds(smaller))
        {
            return true;
        }

        var lost = string.Join(", ", smaller.Sides.Where(side => !union.Sides.Contains(side)));
        throw Refuse.At(state.Sink, expression, $"{Named(field)} `{smaller}`, and `{union}` has no side {lost}, which `::<T>` would lose",
            "A coercion loses nothing; match the union and answer each side as the larger union holds it.", ErrorCodes.Mismatch);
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
        var records = state.Program.Records;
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
    /// elements, each the part `[i]` of it, follow <see cref="Fit"/>. A smaller bound would drop slots, which only a named
    /// conversion does.
    /// </summary>
    private void Rebound(HirExpression expression, ListType from, ListType into, string? field)
    {
        if (!ListType.Holds(into.Capacity!, from.Capacity!))
        {
            var holder = field is null ? $"this {from}" : $"the part `{field}`, a {from},";
            var message = from.Known is not null && into.Known is not null
                ? $"{holder} has {from.Capacity} slots, more than the {into.Capacity} of {into}"
                : $"{holder} has {from.Capacity} slots, which the {into.Capacity} of {into} holds only in the instances where {into.Capacity} is at least {from.Capacity}";
            var help = field is null
                ? $"`::<T>` loses nothing; keep what fits with the named conversion `slice`, as `{Converted(expression)}.slice(0, {into.Capacity})`."
                : $"`::<T>` loses nothing; keep what fits of `{field}` with the named conversion `slice` before the coercion.";
            throw Refuse.At(state.Sink, expression, message, help, ErrorCodes.OverMeasure);
        }

        Fit(expression, from.Element, into.Element, $"{field}[i]");
    }

    /// <summary>
    /// Refuses <paramref name="expression"/>, a value of <paramref name="actual"/> that `::&lt;T&gt;` coerces into
    /// <paramref name="target"/>, a newtype and its representation, when the package that declares the newtype is not
    /// the one the coercion is written in: outside it the newtype is a type of its own, which its package's operators
    /// and conversions alone reach.
    /// </summary>
    private void RequirePackage(HirExpression expression, CkType actual, CkType target)
    {
        if ((actual as DistinctType ?? target as DistinctType) is { } newtype && !Coerces(newtype, expression))
        {
            throw Refuse.At(state.Sink, expression, $"`{newtype}` is a newtype the stdlib declares, and `::<T>` converts it to and from `{newtype.Representation}` there alone",
                "Outside its package a newtype is a type of its own: reach it through the operators and the named conversions it declares.",
                ErrorCodes.NewtypeOutsideItsPackage);
        }
    }

    /// <summary>Whether `::&lt;T&gt;` written at <paramref name="at"/> converts <paramref name="newtype"/> to and from its representation: the package that declares it holds it.</summary>
    private bool Coerces(DistinctType newtype, HirNode at) =>
        state.Program.Roster.InProgram(newtype.Declaration) == state.Program.Roster.InProgram(at);

    /// <summary>
    /// The help for <paramref name="expression"/>, a value of <paramref name="actual"/>, where
    /// <paramref name="expected"/> is wanted when either is a distinct type the coercion here reaches, which converts
    /// from its representation and into it alone; else null.
    /// </summary>
    internal string? Represented(HirExpression expression, CkType actual, CkType expected)
    {
        if (actual is DistinctType from && Coerces(from, expression))
        {
            return $"`{from}` is a newtype over `{from.Representation}`, and converts into it alone, as in `{Converted(expression)}::<{from.Representation}>`.";
        }

        if (expected is DistinctType into && Coerces(into, expression))
        {
            return $"`{into}` is a newtype over `{into.Representation}`, and converts from it alone, as in `{Converted(expression)}::<{into}>`.";
        }

        return null;
    }
}
