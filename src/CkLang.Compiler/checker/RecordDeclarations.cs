using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Reads every record and data declaration: each field's type, by the names the resolver settled, so a type may name
/// one declared after it. Each type is made once, here, and handed on. A variant of a data type is a record, named by
/// its data type's name and its own. A generic record or data type is made once per instantiation, by
/// <see cref="TypeResolver"/>, when one is written. A name declared twice the resolver refused already.
/// </summary>
public static class RecordDeclarations
{
    /// <summary>The one field of a variant written `Some&lt;T&gt;`, the record `Some&lt;T&gt; { value: T }`.</summary>
    public const string ValueField = FieldSymbol.ValueField;

    /// <summary>
    /// <paramref name="declared"/> as <paramref name="type"/>, the instance its <see cref="HirValueType.Instance"/> made:
    /// a record with its fields, or a data type with its variants, each a record of its own. Each field's type is
    /// resolved by <paramref name="resolver"/>, which binds each type parameter to the type argument of the instance.
    /// </summary>
    public static ICheckedValueType Resolve(HirValueType declared, CkType type, TypeResolver resolver, ErrorSink sink) => (declared, type) switch
    {
        (HirRecordDecl record, RecordType made) => new CheckedRecord(made, record, Fields(record.Fields, resolver)),
        (HirData data, DataType union) => new CheckedData(union, data,
            [.. data.Variants.Select(variant => Resolve(variant, RecordType.Of(union, variant.Name.Text), resolver, sink))]),
        _ => throw new InvalidOperationException($"compiler bug: `{type}` is no instance of `{declared.Head.Name.Text}`"),
    };

    /// <summary>A variant. One written `Some&lt;T&gt;` is the record `{ value: T }`.</summary>
    private static CheckedRecord Resolve(HirVariant variant, RecordType type, TypeResolver resolver, ErrorSink sink)
    {
        if (variant is { Fields: null, Head.Generics: { } generics })
        {
            return generics.Parameters is [var only]
                ? new CheckedRecord(type, variant, [new RecordField(ValueField, resolver.Parameter(only))])
                : throw Refuse.At(sink, generics.Span,
                    $"`{variant.Name.Text}` uses {generics.Parameters.Count} type parameters, so its fields are written out",
                    $"Write its fields, as in `{variant.Name.Text}{Spans.Text(generics.Span)} {{ a: …, b: … }}`.", ErrorCodes.VariantFieldsUnwritten);
        }

        return new CheckedRecord(type, variant, Fields(variant.Fields, resolver));
    }

    /// <summary>The fields <paramref name="fields"/> declares, each at its type, or none when it is null.</summary>
    private static List<RecordField> Fields(HirParameterList<HirFieldDecl>? fields, TypeResolver resolver)
    {
        if (fields is null)
        {
            return [];
        }

        return [.. fields.Parameters.Select(field => new RecordField(field.Name.Text, resolver.ResolveStored(field.Type)))];
    }

    /// <summary>
    /// The fields of <paramref name="variant"/> whose type is one of its type parameters, written bare, each with that
    /// parameter: `a: T` in `Some&lt;T, U&gt; { a: T, b: U, c: Int }`, and `value` of a variant written `Some&lt;T&gt;`.
    /// </summary>
    public static IEnumerable<(string Field, HirNode Parameter)> Parameters(HirVariant variant)
    {
        var listed = (variant.Head.Generics?.Parameters ?? []).Select(parameter => parameter.Symbol.Value).OfType<TypeParameterSymbol>()
            .Select(parameter => parameter.Declaration).ToHashSet(ReferenceEqualityComparer.Instance);
        if (variant is { Fields: null, Head.Generics.Parameters: [var only] })
        {
            return only.Symbol.Value is TypeParameterSymbol parameter ? [(ValueField, parameter.Declaration)] : [];
        }

        return (variant.Fields?.Parameters ?? []).Where(field => field.Type is HirNamedType { Arguments: null, Symbol.Value: TypeParameterSymbol bare }
                && listed.Contains(bare.Declaration))
            .Select(field => (field.Name.Text, ((TypeParameterSymbol)((HirNamedType)field.Type).Symbol.Value).Declaration));
    }
}
