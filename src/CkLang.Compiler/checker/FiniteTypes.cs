using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Refuses a type that holds itself. A record, a data value, a union value and a list are stored inline, so a record's
/// fields, a data type's variants, a union's sides and a list's element lie inside the value, and a type met again
/// inside itself has no finite size.
/// A data type is met before its variants, so a variant is always met through its data type.
/// </summary>
public sealed class FiniteTypes(RecordSet records, ErrorSink sink)
{
    private readonly HashSet<CkType> _finite = [];
    private readonly HashSet<CkType> _inProgress = [];

    /// <summary>Refuses into <paramref name="sink"/> the first declared type of <paramref name="records"/> that holds itself.</summary>
    public static void Require(RecordSet records, ErrorSink sink)
    {
        var finite = new FiniteTypes(records, sink);
        foreach (var type in records.Types)
        {
            finite.Hold(type);
        }
    }

    /// <summary>
    /// Holds <paramref name="type"/> and every type it holds inline to holding none of the types around it. A list, a
    /// newtype and a union are passed through to what they hold: none names itself, so a type met again is a record or a
    /// data type.
    /// </summary>
    private void Hold(CkType type)
    {
        if (type is ListType or DistinctType or UnionType)
        {
            foreach (var inside in Inside(type))
            {
                Hold(inside);
            }

            return;
        }

        if (_finite.Contains(type))
        {
            return;
        }

        if (!_inProgress.Add(type))
        {
            throw HoldsItself(type);
        }

        foreach (var inside in Inside(type))
        {
            Hold(inside);
        }

        _inProgress.Remove(type);
        _finite.Add(type);
    }

    /// <summary>
    /// The types a value of <paramref name="type"/> holds inline: a record's fields, a data type's variants, a list's
    /// element, a distinct type's representation, a union's sides.
    /// </summary>
    private IEnumerable<CkType> Inside(CkType type) => type switch
    {
        ListType list => [list.Element],
        DistinctType distinct => [distinct.Representation],
        UnionType union => union.Sides,
        RecordType record => records.Find(record).Fields.Select(field => field.Type),
        DataType data => records.Find(data).Variants.Select(variant => (CkType)variant.Type),
        _ => [],
    };

    /// <summary>Only a record or a data type is met again inside itself: a list, a newtype and a union are passed through.</summary>
    private ReportedRefusal HoldsItself(CkType type)
    {
        var (file, name) = Declared(type);
        return sink.Refuse(file.Place(name.Span), $"`{type}` holds itself, so it has no finite size",
            "A record or a data type cannot contain itself, directly or through another type, a newtype, a union or a list.",
            ErrorCodes.HoldsItself);
    }

    /// <summary>The file and the name that declare a record or a data type.</summary>
    private (SourceText File, Token Name) Declared(CkType type)
    {
        if (records.DataOf(type) is { } data)
        {
            var union = data.Declaration;
            return (union.Span.File, union.Head.Name);
        }

        var record = (records.RecordOf(type)
            ?? throw new InvalidOperationException($"`{type}` holds itself, and only a record or a data type can")).Declaration;
        return (record.Span.File, record.Name);
    }
}
