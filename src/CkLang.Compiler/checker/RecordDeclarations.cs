using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Reads every record and data declaration in two passes: first the names, so a type may name one declared after it,
/// then each field's type. Each type is made once, here, and the second pass hands it on. A variant of a data type is
/// a record, named by its data type's name and its own.
/// </summary>
public sealed class RecordDeclarations(IReadOnlyList<RecordDecl> records, IReadOnlyList<DataDecl> data)
{
    /// <summary>What <see cref="Once"/> names in its help, as in "Give each field its own name."</summary>
    private const string TypeKind = "type";
    private const string VariantKind = "variant";
    private const string FieldKind = "field";

    private readonly IReadOnlyList<(RecordDecl Declaration, RecordType Type)> _records =
        [.. records.Select(record => (record, new RecordType(record.Name.Text)))];

    private readonly IReadOnlyList<(DataDecl Declaration, DataType Type)> _data =
        [.. data.Select(union => (union, new DataType(union.Name.Text)))];

    /// <summary>
    /// The types the program declares, by name: each record and data type, declared once and none a type the stdlib
    /// already declares.
    /// </summary>
    public IReadOnlyDictionary<string, CkType> Names(StdlibTypes stdlib)
    {
        var names = new Dictionary<string, CkType>(StringComparer.Ordinal);
        var declared = _records.Select(record => ((Item)record.Declaration, record.Declaration.Name, (CkType)record.Type))
            .Concat(_data.Select(union => ((Item)union.Declaration, union.Declaration.Name, (CkType)union.Type)));
        foreach (var (declaration, name, type) in declared)
        {
            if (stdlib.Declares(name.Text))
            {
                throw new DiagnosticException(declaration.File, name.Span,
                    $"`{name.Text}` is already a type the stdlib declares", "Give the type its own name.");
            }

            Once(!names.TryAdd(name.Text, type), declaration.File, name, $"the type `{name.Text}` is declared twice", TypeKind);
        }

        return names;
    }

    /// <summary>Every record and data type, each field's type resolved by <paramref name="resolver"/>.</summary>
    public RecordSet Resolve(TypeResolver resolver) =>
        new([.. _records.Select(record => Resolve(record.Declaration, record.Type, resolver))],
            [.. _data.Select(union => Resolve(union.Declaration, union.Type, resolver))]);

    /// <summary>A data type's variants, each declared once and each a record of its own.</summary>
    private static CheckedData Resolve(DataDecl declaration, DataType type, TypeResolver resolver)
    {
        var union = new CheckedData(type, declaration, [.. declaration.Variants.Select(variant =>
            Resolve(variant, new RecordType(Syntax.Path(type.Name, variant.Name.Text)), resolver))]);
        foreach (var variant in union.Variants)
        {
            var name = variant.Declaration.Name;
            Once(union.Variant(name.Text) != variant, variant.Declaration.File, name,
                $"`{type.Name}` declares the variant `{name.Text}` twice", VariantKind);
        }

        return union;
    }

    private static CheckedRecord Resolve(RecordDecl declaration, RecordType type, TypeResolver resolver)
    {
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
