using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `a::b`, always a path, as in `Floor::iadd&lt;i8&gt;` or `Double&lt;Int&gt;::twice`. A lone name is one only when it
/// carries type arguments; else it is a <see cref="NameExpression"/>.
/// </summary>
public sealed class PathExpression(SourceText file, IReadOnlyList<PathSegment> segments) : Expression(file)
{
    public IReadOnlyList<PathSegment> Segments { get; } = segments;

    public override IEnumerable<object?> Parts() => Segments;

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitPath(this);
}
