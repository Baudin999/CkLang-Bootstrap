using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `Name { field: value, … }`, a record literal naming every field. A variant's is named by its path,
/// `Shape::Circle { r: 3 }`, or by its bare name where its data type is expected.
/// </summary>
public sealed class RecordExpression(
    SourceText file,
    IReadOnlyList<PathSegment> name,
    Token open,
    IReadOnlyList<FieldInit> fields,
    Token close) : Expression(file)
{
    /// <summary>The record's name, or the path of a variant: its data type's name, then its own.</summary>
    public IReadOnlyList<PathSegment> Name { get; } = name;

    public Token Open { get; } = open;

    public IReadOnlyList<FieldInit> Fields { get; } = fields;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [.. Name, Open, .. Fields, Close];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitRecord(this);
}
