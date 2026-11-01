using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The fields of a variant, as a literal writes them and a match pattern binds them, by one rule for both: a field must
/// be declared, and a variant written `Some&lt;T&gt;` alone holds one value in parentheses. A field named twice the
/// resolver refused already.
/// </summary>
public static class VariantFields
{
    /// <summary>
    /// A variant is built by a call, `Some(5)`, and matched by `Some(v)`, only when it is written `Some&lt;T&gt;`, whose
    /// one field is its value; one refused is named <paramref name="at"/>.
    /// </summary>
    public static void RequireOneValue(CheckedRecord declared, HirSpan at, ErrorSink sink)
    {
        if (!declared.HoldsOneValue)
        {
            throw Refuse.At(sink, at,
                $"`{declared.Type}` is not written `{declared.Name}<T>`, so it holds no one value in parentheses",
                $"Write its fields in braces, or its name alone when it has none, as in `{declared.Type}`.");
        }
    }

    /// <summary>
    /// The field of <paramref name="declared"/> that <paramref name="name"/> names, which a literal writes or a pattern
    /// binds at <paramref name="at"/>, added to <paramref name="named"/>. One it does not declare is refused; one named
    /// twice the resolver refused already.
    /// </summary>
    public static RecordField Field(CheckedRecord declared, HirSpan at, Token name, ISet<string> named, ErrorSink sink)
    {
        var field = declared.Field(name.Text) ?? throw Refuse.At(sink, at, name,
            $"{declared.Type} has no field `{name.Text}`", "Name only the fields the record declares.", ErrorCodes.NoField);
        return named.Add(field.Name) ? field : throw new ReportedRefusal();
    }
}
