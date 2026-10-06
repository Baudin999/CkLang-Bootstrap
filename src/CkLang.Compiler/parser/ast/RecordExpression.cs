using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`Name { field: value, … }`, a record literal naming every field.</summary>
public sealed class RecordExpression(
    SourceText file,
    Token name,
    Token open,
    IReadOnlyList<FieldInit> fields,
    Token close) : Expression(file)
{
    public Token Name { get; } = name;

    public Token Open { get; } = open;

    public IReadOnlyList<FieldInit> Fields { get; } = fields;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Name, Open, .. Fields, Close];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitRecord(this);
}
