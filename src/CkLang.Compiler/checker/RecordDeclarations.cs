using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Reads every record declaration in two passes: first the names, so a record may name one declared after it, then
/// each field's type.
/// </summary>
public static class RecordDeclarations
{
    /// <summary>The records' names, each declared once and none a type the stdlib already declares.</summary>
    public static IReadOnlySet<string> Names(IReadOnlyList<RecordDecl> declarations, StdlibTypes stdlib)
    {
        var names = new HashSet<string>(StringComparer.Ordinal);
        foreach (var declaration in declarations)
        {
            var name = declaration.Name.Text;
            if (stdlib.Declares(name))
            {
                throw new DiagnosticException(declaration.File, declaration.Name.Span,
                    $"`{name}` is already a type the stdlib declares", "Give the record its own name.");
            }

            if (!names.Add(name))
            {
                throw new DiagnosticException(declaration.File, declaration.Name.Span,
                    $"the record `{name}` is declared twice", "Give each record its own name.");
            }
        }

        return names;
    }

    public static CheckedRecord Resolve(RecordDecl declaration, TypeResolver resolver)
    {
        var fields = new List<RecordField>();
        foreach (var field in declaration.Fields)
        {
            if (fields.Any(seen => seen.Name == field.Name.Text))
            {
                throw new DiagnosticException(field.File, field.Name.Span,
                    $"`{declaration.Name.Text}` declares the field `{field.Name.Text}` twice",
                    "Give each field its own name.");
            }

            fields.Add(new RecordField(field.Name.Text, resolver.ResolveStored(field.Type!)));
        }

        return new CheckedRecord(new RecordType(declaration.Name.Text), declaration, fields);
    }
}
