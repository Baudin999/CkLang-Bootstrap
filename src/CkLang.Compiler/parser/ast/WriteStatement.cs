using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `mut place with value;` writes value in place, and `mut place with { a: x, b: y };` writes those fields of the
/// place in place. `place = value;` and `place = { a: x };` are the same writes, which only an imperative region holds.
/// The place is a name, a field or a list slot. A match arm without braces writes without the `;`.
/// </summary>
public sealed class WriteStatement(
    SourceText file,
    Token? mut,
    Expression target,
    Token separator,
    Expression? value,
    FieldUpdate? fields,
    Token? semicolon) : Statement(file)
{
    /// <summary>The `mut` of `mut place with value`, or null for `place = value`.</summary>
    public Token? Mut { get; } = mut;

    public Expression Target { get; } = target;

    /// <summary>The `with` of `mut place with value`, or the `=` of `place = value`.</summary>
    public Token Separator { get; } = separator;

    /// <summary>The value written, or null when <see cref="Fields"/> writes the place's fields.</summary>
    public Expression? Value { get; } = value;

    /// <summary>The fields written, or null when <see cref="Value"/> writes the place.</summary>
    public FieldUpdate? Fields { get; } = fields;

    public Token? Semicolon { get; } = semicolon;

    public override IEnumerable<object?> Parts() => [Mut, Target, Separator, Value, Fields, Semicolon];

    public override void Accept(IStatementVisitor visitor) => visitor.VisitWrite(this);
}
