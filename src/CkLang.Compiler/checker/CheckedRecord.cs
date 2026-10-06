using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>A record whose field types all resolved, in source order, which is the layout order.</summary>
public sealed record CheckedRecord(RecordType Type, RecordDecl Declaration, IReadOnlyList<RecordField> Fields)
{
    public RecordField? Field(string name) => Fields.FirstOrDefault(field => field.Name == name);
}
