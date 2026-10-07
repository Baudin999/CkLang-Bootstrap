using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `record Name { field: Type, … }`, or a variant of a data type, `| Circle { r: Int }`, which is a record opened by
/// its `|`. A variant without fields, `| Red`, is an empty record. The source order of the fields is their layout order.
/// </summary>
public sealed class RecordDecl(SourceText file, Token keyword, Token name, ParameterList? fields) : Item(file)
{
    /// <summary>`record`, or the `|` that opens a variant.</summary>
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    /// <summary>The braces and the fields, each with its colon and type; null for a variant without fields.</summary>
    public ParameterList? FieldList { get; } = fields;

    public IReadOnlyList<Parameter> Fields => FieldList?.Parameters ?? [];

    public override IEnumerable<object?> Parts() => [Keyword, Name, FieldList];
}
