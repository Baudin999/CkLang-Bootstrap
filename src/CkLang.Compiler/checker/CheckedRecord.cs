using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>A record whose field types all resolved, in source order, which is the layout order.</summary>
public sealed record CheckedRecord(RecordType Type, RecordDecl Declaration, IReadOnlyList<RecordField> Fields)
{
    public RecordField? Field(string name) => Fields.FirstOrDefault(field => field.Name == name);

    /// <summary>
    /// The name the field <paramref name="name"/>, which it holds, is declared by: one of its fields, or the type
    /// parameter of a variant written `Some&lt;T&gt;`. For the agreement leg alone.
    /// </summary>
    public Lexer.Token FieldName(string name) =>
        Declaration.FieldList is null ? Declaration.Generics!.Parameters[0].Name : Declaration.Fields.First(field => field.Name.Text == name).Name;
}
