using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// The condition of a comprehension written without a filter: `[for n in l => e]` means `[for n in l if true => e]`.
/// No source spells it, so it has no tokens and prints nothing, and no node lists it among its parts.
/// </summary>
public sealed class TrueExpression(SourceText file) : Expression(file)
{
    public override IEnumerable<object?> Parts() => [];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitTrue(this);
}
