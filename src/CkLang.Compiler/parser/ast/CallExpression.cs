using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`callee(a, b)`: a call, as in `trait.add(a, b)` or `Floor::iadd&lt;i64&gt;(a, b)`.</summary>
public sealed class CallExpression(
    SourceText file,
    Expression callee,
    Token open,
    IReadOnlyList<ListElement> arguments,
    Token close) : Expression(file)
{
    public Expression Callee { get; } = callee;

    public Token Open { get; } = open;

    public IReadOnlyList<ListElement> Arguments { get; } = arguments;

    public Token Close { get; } = close;

    /// <summary>The path the callee is written as, `Util::double` in `Util::double(4)`, or null for any other callee.</summary>
    public PathExpression? Path => Callee as PathExpression;

    public override IEnumerable<object?> Parts() => [Callee, Open, .. Arguments, Close];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitCall(this);
}
