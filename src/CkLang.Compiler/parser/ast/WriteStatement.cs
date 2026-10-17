using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `mut place with value;` writes value in place, and `mut place with { a: x, b: y };` writes those fields of the
/// place in place. The place is a name, a field or a list slot. A match arm without braces writes without the `;`.
/// </summary>
public sealed class WriteStatement(
    SourceText file,
    Token mut,
    Expression target,
    Token with,
    Expression? value,
    FieldUpdate? fields,
    Token? semicolon) : Statement(file)
{
    public Token Mut { get; } = mut;

    public Expression Target { get; } = target;

    public Token With { get; } = with;

    /// <summary>The value written, or null when <see cref="Fields"/> writes the place's fields.</summary>
    public Expression? Value { get; } = value;

    /// <summary>The fields written, or null when <see cref="Value"/> writes the place.</summary>
    public FieldUpdate? Fields { get; } = fields;

    public Token? Semicolon { get; } = semicolon;

    public override IEnumerable<object?> Parts() => [Mut, Target, With, Value, Fields, Semicolon];

    public override void Accept(IStatementVisitor visitor) => visitor.VisitWrite(this);
}
