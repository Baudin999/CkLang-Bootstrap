using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A condition and the branch each outcome takes. The `if` of a written operator, as `a &amp;&amp; b`, is one too: its <see cref="Operator"/> names the glyph it was written as, and its span is synthetic.</summary>
public sealed class HirIf : HirExpression
{
    public required HirExpression Condition { get; init; }

    public required HirBlock Then { get; init; }

    /// <summary>The else branch, or null; `else if` is a block whose last statement or tail is the next `if`.</summary>
    public HirBlock? Otherwise { get; init; }

    /// <summary>The written `if`, or null for a written operator's `if`.</summary>
    public Token? IfWord { get; init; }

    /// <summary>The glyph a written operator's `if` was written as, as `&amp;&amp;`; else null.</summary>
    public Token? Operator { get; init; }

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitIf(this);
}
