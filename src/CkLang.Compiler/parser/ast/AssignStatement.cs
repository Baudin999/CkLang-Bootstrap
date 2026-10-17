using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `target = value;` inside an imperative region, which means exactly `mut target with value;`. A match arm without
/// braces assigns without the `;`.
/// </summary>
public sealed class AssignStatement(SourceText file, Expression target, Token equals, Expression value, Token? semicolon) : Statement(file)
{
    public Expression Target { get; } = target;

    public Token EqualsSign { get; } = equals;

    public Expression Value { get; } = value;

    public Token? Semicolon { get; } = semicolon;

    public override IEnumerable<object?> Parts() => [Target, EqualsSign, Value, Semicolon];

    public override void Accept(IStatementVisitor visitor) => visitor.VisitAssign(this);
}
