using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `callee(a, b)`: a call, as in `trait.add(a, b)` or `Floor::iadd&lt;i64&gt;(a, b)`. `mut x.m(a)` passes its receiver
/// x mut, as `m(mut x, a)` would.
/// </summary>
public sealed class CallExpression(
    SourceText file,
    Token? mut,
    Expression callee,
    Token open,
    IReadOnlyList<CallArgument> arguments,
    Token close) : Expression(file)
{
    /// <summary>The `mut` of `mut x.m(a)`, which passes the receiver x mut, or null.</summary>
    public Token? Mut { get; } = mut;

    public Expression Callee { get; } = callee;

    public Token Open { get; } = open;

    public IReadOnlyList<CallArgument> Arguments { get; } = arguments;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Mut, Callee, Open, .. Arguments, Close];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitCall(this);
}
