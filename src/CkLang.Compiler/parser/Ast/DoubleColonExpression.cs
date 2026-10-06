using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `a::B`, one form whatever its sides are. The checker decides by name resolution: a value before `::` makes a
/// coercion, `(n)::i8` or `i::usize`; a module or a type makes a path, `Floor::iadd`. The right side is a type, or
/// `&lt;…&gt;`, the type arguments of a path: `Floor::iadd::&lt;i64&gt;`.
/// </summary>
public sealed class DoubleColonExpression(
    SourceText file,
    Expression left,
    Token separator,
    TypeRef? target,
    TypeArguments? arguments) : Expression(file)
{
    public Expression Left { get; } = left;

    public Token Separator { get; } = separator;

    /// <summary>The type or name after `::`, or null when type arguments follow it.</summary>
    public TypeRef? Target { get; } = target;

    public TypeArguments? Arguments { get; } = arguments;

    public override IEnumerable<object?> Parts() => [Left, Separator, Target, Arguments];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitDoubleColon(this);
}
