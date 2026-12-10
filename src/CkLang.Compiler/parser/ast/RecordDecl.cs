using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `record Name { field: Type, … }`, `record Pair&lt;A, B&gt; { first: A, second: B }`, which declares its type
/// parameters, `record EndOfInput`, a record of no field, written without braces, or a variant of a data type,
/// `| Circle { r: Int }`, which is a record opened by its `|`. A variant without fields, `| Red`, is an empty record. A
/// variant of a generic data type names the type parameters it uses, `| Some&lt;T, U&gt; { a: T, b: U }`;
/// `| Some&lt;T&gt;` alone is the record `{ value: T }`. The source order of the fields is their layout order.
/// </summary>
public sealed class RecordDecl(SourceText file, Token keyword, Token name, ParameterList? generics, ParameterList? fields)
    : Item(file)
{
    /// <summary>`record`, or the `|` that opens a variant.</summary>
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    /// <summary>
    /// The type parameters a record declares, or a variant uses, `&lt;T&gt;`; null for a record that declares none and
    /// a variant that uses none.
    /// </summary>
    public ParameterList? Generics { get; } = generics;

    /// <summary>The braces and the fields, each with its colon and type; null for a record or a variant without fields.</summary>
    public ParameterList? FieldList { get; } = fields;

    public IReadOnlyList<Parameter> Fields => FieldList?.Parameters ?? [];

    public override void Accept(IItemVisitor visitor) => visitor.VisitRecord(this);

    public override object?[] Parts() => [Keyword, Name, Generics, FieldList];
}
