using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>Checks a record literal: a declared record, and every field written exactly once with a value of its type.</summary>
public sealed class RecordLiterals(RecordSet records, ExpectedTypes expected)
{
    public CkType Check(RecordExpression literal)
    {
        var declared = records.Named(literal.Name.Text)
            ?? throw new DiagnosticException(literal.File, literal.Name.Span,
                $"no record named `{literal.Name.Text}` is declared", "Declare it with `record`, or check the name.",
                code: ErrorCodes.UnknownType);
        var written = new HashSet<string>(StringComparer.Ordinal);
        foreach (var init in literal.Fields)
        {
            var field = declared.Field(init.Name.Text)
                ?? throw new DiagnosticException(init.File, init.Name.Span,
                    $"{declared.Type} has no field `{init.Name.Text}`", "Write only the fields the record declares.");
            if (!written.Add(field.Name))
            {
                throw new DiagnosticException(init.File, init.Name.Span, $"the field `{field.Name}` is written twice",
                    "Write each field once.");
            }

            expected.Expect(init.Value, field.Type);
        }

        var missing = declared.Fields.FirstOrDefault(field => !written.Contains(field.Name));
        return missing is null
            ? declared.Type
            : throw new DiagnosticException(literal.File, literal.Span,
                $"this {declared.Type} does not write its field `{missing.Name}`", "A record literal writes every field.");
    }
}
