using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Reads every record and data declaration in two passes: first the names, so a type may name one declared after it,
/// then each field's type. Each type is made once, here, and the second pass hands it on. A variant of a data type is
/// a record, named by its data type's name and its own. A generic data type is made once per instantiation, by
/// <see cref="TypeResolver"/>, when one is written.
/// </summary>
public sealed class RecordDeclarations(IReadOnlyList<RecordDecl> records, IReadOnlyList<DataDecl> data)
{
    /// <summary>What <see cref="Once"/> names in its help, as in "Give each field its own name."</summary>
    private const string TypeKind = "type";
    private const string VariantKind = "variant";
    private const string FieldKind = "field";

    /// <summary>The one field of a variant written `Some&lt;T&gt;`, the record `Some&lt;T&gt; { value: T }`.</summary>
    public const string ValueField = "value";

    private readonly IReadOnlyList<(RecordDecl Declaration, RecordType Type)> _records =
        [.. records.Select(record => (record, new RecordType(record.Name.Text)))];

    private readonly IReadOnlyList<(DataDecl Declaration, DataType Type)> _data =
        [.. data.Where(union => union.Generics is null).Select(union => (union, new DataType(union.Name.Text)))];

    private readonly IReadOnlyList<DataDecl> _generic = [.. data.Where(union => union.Generics is not null)];

    /// <summary>
    /// The types the program declares, by name: each record and data type, declared once and none a type the stdlib
    /// already declares. A generic data type is no type until its type arguments are written, so it is named alone.
    /// </summary>
    public IReadOnlyDictionary<string, CkType> Names(StdlibTypes stdlib)
    {
        var names = new Dictionary<string, CkType>(StringComparer.Ordinal);
        var declared = _records.Select(record => ((Item)record.Declaration, record.Declaration.Name, (CkType?)record.Type))
            .Concat(_data.Select(union => ((Item)union.Declaration, union.Declaration.Name, (CkType?)union.Type)))
            .Concat(_generic.Select(union => ((Item)union, union.Name, (CkType?)null)));
        var seen = new HashSet<string>(StringComparer.Ordinal);
        foreach (var (declaration, name, type) in declared)
        {
            if (stdlib.Declares(name.Text))
            {
                throw new DiagnosticException(declaration.File, name.Span,
                    $"`{name.Text}` is already a type the stdlib declares", "Give the type its own name.");
            }

            Once(!seen.Add(name.Text), declaration.File, name, $"the type `{name.Text}` is declared twice", TypeKind);
            if (type is not null)
            {
                names[name.Text] = type;
            }
        }

        return names;
    }

    /// <summary>The name each record and data type without type parameters is declared by, for the agreement leg alone.</summary>
    public IReadOnlyDictionary<string, Token> DeclaredNames() =>
        _records.Select(record => record.Declaration.Name).Concat(_data.Select(union => union.Declaration.Name))
            .GroupBy(name => name.Text, StringComparer.Ordinal).ToDictionary(named => named.Key, named => named.First(), StringComparer.Ordinal);

    /// <summary>Each variant of every data type of <paramref name="data"/> lists only type parameters its data type declares.</summary>
    public static void RequireParameters(IEnumerable<DataDecl> data)
    {
        foreach (var union in data)
        {
            RequireParameters(union);
        }
    }

    /// <summary>
    /// Each variant of <paramref name="union"/> lists only type parameters its data type declares, checked where it
    /// is declared, before any instantiation.
    /// </summary>
    private static void RequireParameters(DataDecl union)
    {
        var declared = (union.Generics?.Parameters ?? []).Select(parameter => parameter.Name.Text).ToHashSet(StringComparer.Ordinal);
        var unknown = union.Variants.SelectMany(variant => variant.Generics?.Parameters ?? [])
            .FirstOrDefault(parameter => !declared.Contains(parameter.Name.Text));
        if (unknown is not null)
        {
            throw new DiagnosticException(unknown.File, unknown.Name.Span,
                $"`{union.Name.Text}` declares no type parameter `{unknown.Name.Text}`",
                "A variant uses the type parameters its data type declares, as in `data Option<T> { | Some<T> | None }`.",
                code: ErrorCodes.UnknownType);
        }
    }

    /// <summary>
    /// The fields of <paramref name="variant"/> whose type is one of its type parameters, written bare, each with that
    /// parameter: `a: T` in `Some&lt;T, U&gt; { a: T, b: U, c: Int }`, and `value` of a variant written `Some&lt;T&gt;`.
    /// </summary>
    public static IEnumerable<(string Field, string Parameter)> Parameters(RecordDecl variant)
    {
        var listed = (variant.Generics?.Parameters ?? []).Select(parameter => parameter.Name.Text).ToHashSet(StringComparer.Ordinal);
        if (variant is { FieldList: null, Generics.Parameters: [var only] })
        {
            return [(ValueField, only.Name.Text)];
        }

        return variant.Fields.Where(field => field.Type is { Arguments: null } type && listed.Contains(type.Name.Text))
            .Select(field => (field.Name.Text, field.Type!.Name.Text));
    }

    /// <summary>The generic data types, by name, each made per instantiation.</summary>
    public IReadOnlyDictionary<string, DataDecl> Generic() => _generic.ToDictionary(union => union.Name.Text, StringComparer.Ordinal);

    /// <summary>
    /// Every record and data type, each field's type resolved by <paramref name="resolver"/>, and every instantiation
    /// of a generic data type it makes, then or later.
    /// </summary>
    public RecordSet Resolve(TypeResolver resolver) =>
        new([.. _records.Select(record => Resolve(record.Declaration, record.Type, resolver))],
            [.. _data.Select(union => Resolve(union.Declaration, union.Type, resolver))], resolver);

    /// <summary>
    /// A data type's variants, each declared once and each a record of its own, whose fields name the type parameters
    /// it lists.
    /// </summary>
    public static CheckedData Resolve(DataDecl declaration, DataType type, TypeResolver resolver)
    {
        var union = new CheckedData(type, declaration, [.. declaration.Variants.Select(variant =>
            Resolve(variant, RecordType.Of(type, variant.Name.Text), resolver.For(variant)))]);
        foreach (var variant in union.Variants)
        {
            var name = variant.Declaration.Name;
            Once(union.Variant(name.Text) != variant, variant.Declaration.File, name,
                $"`{type.Name}` declares the variant `{name.Text}` twice", VariantKind);
        }

        return union;
    }

    /// <summary>A record or a variant. A variant written `Some&lt;T&gt;` is the record `{ value: T }`.</summary>
    private static CheckedRecord Resolve(RecordDecl declaration, RecordType type, TypeResolver resolver)
    {
        if (declaration is { FieldList: null, Generics: { } generics })
        {
            return generics.Parameters is [var only]
                ? new CheckedRecord(type, declaration, [new RecordField(ValueField, resolver.Resolve(new TypeRef(only.File, only.Name, null)))])
                : throw new DiagnosticException(declaration.File, generics.Span,
                    $"`{declaration.Name.Text}` uses {generics.Parameters.Count} type parameters, so its fields are written out",
                    $"Write its fields, as in `{declaration.Name.Text}{declaration.File.Slice(generics.Span)} {{ a: …, b: … }}`.");
        }

        var fields = new List<RecordField>();
        foreach (var field in declaration.Fields)
        {
            Once(fields.Exists(seen => seen.Name == field.Name.Text), field.File, field.Name,
                $"`{type.Name}` declares the field `{field.Name.Text}` twice", FieldKind);
            fields.Add(new RecordField(field.Name.Text, resolver.ResolveStored(field.Type!)));
        }

        return new CheckedRecord(type, declaration, fields);
    }

    /// <summary>Refuses a <paramref name="kind"/> named a second time, at its second name.</summary>
    private static void Once(bool twice, SourceText file, Token name, string message, string kind)
    {
        if (twice)
        {
            throw new DiagnosticException(file, name.Span, message, $"Give each {kind} its own name.",
                code: ErrorCodes.Duplicate);
        }
    }
}
