using System.Globalization;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks what a written `::<T>` converts, and words the help of a mismatch that a conversion would mend. A value
/// converts within a class and loses nothing: integers, floats that hold them exactly, an instance of a type into one
/// whose lists all take a larger bound, unions into larger unions, a newtype and its representation inside the package
/// that declares it. Any conversion that rounds is a named function, never a `::<T>`.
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
    /// A value meets a written `::<T>`, which converts within a class: an integer narrows there, and an instance of a
    /// type takes another instance by <see cref="Fit"/>. A newtype converts from its representation and into it,
    /// so its every value has an exact value on the other side. An integer type, or a float type, converts into a float
    /// type that holds every value of it exactly, and loses nothing: i16 and f32 into f32 and f64. Any other pair of
    /// number types loses information one way, as a float into an integer, f64 into f32 or i32 into f32, so it does not
    /// convert by `::<T>`: a named conversion says how it rounds. A Char converts into an integer type as its leaf, an
    /// unsigned 32-bit integer, does, and into nothing else. An expected
    /// literal takes the target type, or the representation of a newtype target, when it fits, as in
    /// <see cref="TypeChecker.Expect"/>.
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

        if (target is FloatType number && number.HoldsAll(actual))
        {
            return;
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

        if (actual is IntegerType or FloatType && target is IntegerType or FloatType)
        {
            throw Refuse.At(state.Sink, expression, (actual, target) switch
                {
                    (IntegerType wide, FloatType holder) =>
                        $"this is {actual}, which `::<{target}>` does not convert: {target} holds every integer exactly only within 2^{holder.Format.Precision} of zero, and {actual} reaches {wide.Max}",
                    (FloatType wider, FloatType narrower) =>
                        $"this is {actual}, which `::<{target}>` does not convert: {target} holds {narrower.Format.Precision} significant bits and a narrower range, where {actual} holds {wider.Format.Precision}",
                    _ => $"this is {actual}, which `::<{target}>` does not convert: an integer holds no fraction, no NaN and no infinity",
                },
                LossyHelp, ErrorCodes.LossyCoercion);
        }

        if (Instances(actual, target))
        {
            Fit(expression, actual, target, null);
            return;
        }

        if (target is UnionType union && Joins(expression, actual, union))
        {
            return;
        }

        throw Refuse.At(state.Sink, expression, $"this is {actual}, which does not convert into {target}",
            Represented(expression, actual, target) ?? "A conversion stays within one class: integers, truth, text, lists, or one record.",
            ErrorCodes.Mismatch);
    }

    /// <summary>
    /// Whether a value of <paramref name="actual"/> meets a written `::<T>` of <paramref name="union"/> and loses nothing:
    /// it is a value of one of its sides, or of a smaller union whose every side it holds, which takes the tag of its
    /// side there. A union that holds a side <paramref name="union"/> lacks would lose it, so it is refused.
    /// </summary>
    private bool Joins(HirExpression expression, CkType actual, UnionType union)
    {
        if (actual is not UnionType from)
        {
            return union.Sides.Contains(actual);
        }

        return union.Holds(from) ? true : throw Refuse.At(state.Sink, expression,
            $"this is `{from}`, and `{union}` has no side {string.Join(", ", from.Sides.Where(side => !union.Sides.Contains(side)))}, which `::<T>` would lose",
            "A coercion loses nothing; match the union and answer each side as the larger union holds it.", ErrorCodes.Mismatch);
    }

    /// <summary>
    /// The one fit rule of `::&lt;T&gt;` between two instances of one type: a value of <paramref name="from"/> fits
    /// <paramref name="into"/> when every list in it, a string among them, keeps its element type and takes a bound at
    /// least its own, so every slot keeps its index, its bit and its value and the slots past them are empty. A record
    /// fits field by field, a data type variant by variant and field by field, and a newtype by its representation; every
    /// other part stays the type it is. Two instances whose every part is the same type differ in a number no part holds,
    /// which says what the value means, as the places of `Decimal&lt;p&gt;` do, so they do not convert.
    /// <paramref name="field"/> names the field <paramref name="from"/> lies in, null for the value itself; a refusal
    /// names it.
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

        if (!Instances(from, into))
        {
            throw Refuse.At(state.Sink, expression, $"{Named(field)} {from}, which does not convert into {into}",
                "A coercion between two instances of one type changes the bounds of their lists, and every other part stays the type it is.",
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

    /// <summary>
    /// Whether <paramref name="from"/> and <paramref name="into"/> are two instances of one type, which may differ in the
    /// numbers they take: two lists, a string among them, or two instances of one record, one data type or one newtype.
    /// </summary>
    private static bool Instances(CkType from, CkType into) => (from, into) switch
    {
        (ListType, ListType) => true,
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
    private IReadOnlyList<(string Name, CkType From, CkType Into)> Parts(CkType from, CkType into)
    {
        var records = state.Program.Records;
        if (from is DistinctType newtype && into is DistinctType wider)
        {
            return [(string.Empty, newtype.Representation, wider.Representation)];
        }

        if (records.DataOf(from) is { } data && records.DataOf(into) is { } widerData)
        {
            return [.. data.Variants.Zip(widerData.Variants).SelectMany(pair => Fields(pair.First, pair.Second, $"{pair.First.Name}."))];
        }

        return Fields(records.Find((RecordType)from), records.Find((RecordType)into), string.Empty);
    }

    /// <summary>The fields of <paramref name="record"/> beside those of <paramref name="wider"/>, each named after <paramref name="prefix"/>.</summary>
    private static IReadOnlyList<(string Name, CkType From, CkType Into)> Fields(CheckedRecord record, CheckedRecord wider, string prefix) =>
        [.. record.Fields.Zip(wider.Fields).Select(pair => ($"{prefix}{pair.First.Name}", pair.First.Type, pair.Second.Type))];

    /// <summary>
    /// The name of the part <paramref name="part"/> names inside the field <paramref name="field"/> names, null for the
    /// value itself. A newtype's representation has no name, so it is named as the newtype is.
    /// </summary>
    private static string? Path(string? field, string part)
    {
        if (part.Length == 0)
        {
            return field;
        }

        return field is null ? part : $"{field}.{part}";
    }

    /// <summary>How a refusal opens on the field <paramref name="field"/> names, or on the value itself when it is null.</summary>
    private static string Named(string? field) => field is null ? "this is" : $"the field `{field}` is";

    /// <summary>
    /// A list or a string, the value itself or the field <paramref name="field"/> names, meets a written `::<T>` of
    /// another bound when it loses nothing: its element type stays, and the bound of <paramref name="into"/> is at least
    /// the bound of <paramref name="from"/>. A smaller bound would drop slots, which only a named conversion does.
    /// </summary>
    private void Rebound(HirExpression expression, ListType from, ListType into, string? field)
    {
        if (from.Element != into.Element)
        {
            throw Refuse.At(state.Sink, expression, $"{Named(field)} {from}, whose elements are {from.Element}, and {into} holds {into.Element}",
                "A coercion changes the bound of a list, and keeps its element type.", ErrorCodes.ElementMismatch);
        }

        if (ListType.Holds(into.Capacity!, from.Capacity!))
        {
            return;
        }

        var holder = field is null ? $"this {from}" : $"the field `{field}`, a {from},";
        var message = from.Known is not null && into.Known is not null
            ? $"{holder} has {from.Capacity} slots, more than the {into.Capacity} of {into}"
            : $"{holder} has {from.Capacity} slots, which the {into.Capacity} of {into} holds only in the instances where {into.Capacity} is at least {from.Capacity}";
        var help = field is null
            ? $"`::<T>` loses nothing; keep what fits with the named conversion `slice`, as `{Converted(expression)}.slice(0, {into.Capacity})`."
            : $"`::<T>` loses nothing; keep what fits of `{field}` with the named conversion `slice` before the coercion.";
        throw Refuse.At(state.Sink, expression, message, help, ErrorCodes.OverMeasure);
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
    internal string? Represented(HirExpression expression, CkType actual, CkType expected) =>
        actual is DistinctType from && Coerces(from, expression)
            ? $"`{from}` is a newtype over `{from.Representation}`, and converts into it alone, as in `{Converted(expression)}::<{from.Representation}>`."
            : expected is DistinctType into && Coerces(into, expression)
                ? $"`{into}` is a newtype over `{into.Representation}`, and converts from it alone, as in `{Converted(expression)}::<{into}>`."
                : null;
}
