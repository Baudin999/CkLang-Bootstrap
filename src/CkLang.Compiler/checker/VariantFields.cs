using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The fields of a variant, as a literal writes them and a match pattern binds them, by one rule for both: a field is
/// named once and must be declared, and a variant written `Some&lt;T&gt;` alone holds one value in parentheses.
/// </summary>
public static class VariantFields
{
    /// <summary>
    /// A variant is built by a call, `Some(5)`, and matched by `Some(v)`, only when it is written `Some&lt;T&gt;`, whose
    /// one field is its value; one refused is named <paramref name="at"/>.
    /// </summary>
    public static void RequireOneValue(CheckedRecord declared, Node at)
    {
        if (declared.Declaration is not { FieldList: null, Generics.Parameters: [_] })
        {
            throw new DiagnosticException(at.File, at.Span,
                $"`{declared.Type}` is not written `{declared.Declaration.Name.Text}<T>`, so it holds no one value in parentheses",
                $"Write its fields in braces, or its name alone when it has none, as in `{declared.Type}`.");
        }
    }

    /// <summary>
    /// The field of <paramref name="declared"/> that <paramref name="name"/> names, which a literal writes or a pattern
    /// binds at <paramref name="at"/>, added to <paramref name="named"/>. One it does not declare, or names twice, is
    /// refused.
    /// </summary>
    public static RecordField Field(CheckedRecord declared, Node at, Token name, ISet<string> named)
    {
        var field = declared.Field(name.Text) ?? throw new DiagnosticException(at.File, name.Span,
            $"{declared.Type} has no field `{name.Text}`", "Name only the fields the record declares.");
        return named.Add(field.Name) ? field : throw new DiagnosticException(at.File, name.Span,
            $"the field `{field.Name}` is named twice", "Name each field once.");
    }
}
