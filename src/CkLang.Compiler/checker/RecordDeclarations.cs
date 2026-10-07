using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Reads every record and data declaration in two passes: first the names, so a type may name one declared after it,
/// then each field's type. A variant of a data type is a record, named by its data type's name and its own.
/// </summary>
public static class RecordDeclarations
{
    /// <summary>How a variant's record is named after its data type, as in `Shape::Circle`.</summary>
    private const string VariantSeparator = "::";

    /// <summary>
    /// The types the program declares, by name: each record and data type, declared once and none a type the stdlib
    /// already declares.
    /// </summary>
    public static IReadOnlyDictionary<string, CkType> Names(IReadOnlyList<RecordDecl> records, IReadOnlyList<DataDecl> data,
        StdlibTypes stdlib)
    {
        var names = new Dictionary<string, CkType>(StringComparer.Ordinal);
        var declared = records.Select(record => ((Item)record, record.Name, (CkType)new RecordType(record.Name.Text)))
            .Concat(data.Select(union => ((Item)union, union.Name, (CkType)new DataType(union.Name.Text))));
        foreach (var (declaration, name, type) in declared)
        {
            if (stdlib.Declares(name.Text))
            {
                throw new DiagnosticException(declaration.File, name.Span,
                    $"`{name.Text}` is already a type the stdlib declares", "Give the type its own name.");
            }

            if (!names.TryAdd(name.Text, type))
            {
                throw new DiagnosticException(declaration.File, name.Span, $"the type `{name.Text}` is declared twice",
                    "Give each type its own name.", code: ErrorCodes.Duplicate);
            }
        }

        return names;
    }

    public static CheckedRecord Resolve(RecordDecl declaration, TypeResolver resolver) =>
        Resolve(declaration, declaration.Name.Text, resolver);

    /// <summary>A data type's variants, each declared once and each a record of its own.</summary>
    public static CheckedData Resolve(DataDecl declaration, TypeResolver resolver)
    {
        var variants = new List<CheckedRecord>();
        foreach (var variant in declaration.Variants)
        {
            var name = variant.Name.Text;
            if (variants.Exists(seen => seen.Declaration.Name.Text == name))
            {
                throw new DiagnosticException(variant.File, variant.Name.Span,
                    $"`{declaration.Name.Text}` declares the variant `{name}` twice", "Give each variant its own name.",
                    code: ErrorCodes.Duplicate);
            }

            variants.Add(Resolve(variant, $"{declaration.Name.Text}{VariantSeparator}{name}", resolver));
        }

        return new CheckedData(new DataType(declaration.Name.Text), declaration, variants);
    }

    private static CheckedRecord Resolve(RecordDecl declaration, string name, TypeResolver resolver)
    {
        var fields = new List<RecordField>();
        foreach (var field in declaration.Fields)
        {
            if (fields.Exists(seen => seen.Name == field.Name.Text))
            {
                throw new DiagnosticException(field.File, field.Name.Span, $"`{name}` declares the field `{field.Name.Text}` twice",
                    "Give each field its own name.", code: ErrorCodes.Duplicate);
            }

            fields.Add(new RecordField(field.Name.Text, resolver.ResolveStored(field.Type!)));
        }

        return new CheckedRecord(new RecordType(name), declaration, fields);
    }

}
