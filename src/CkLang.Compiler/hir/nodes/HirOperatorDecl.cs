using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`operator infix + { precedence: 9, trait: Add&lt;A, B, R&gt; } (a: A, b: B) -&gt; R = trait.add(a, b)`.</summary>
public sealed class HirOperatorDecl : HirItem
{
    public required Token Keyword { get; init; }

    public required Token Fixity { get; init; }

    /// <summary>The glyph's tokens.</summary>
    public required IReadOnlyList<Token> Glyph { get; init; }

    public required IReadOnlyList<HirAttribute> Attributes { get; init; }

    public required HirParameterList Parameters { get; init; }

    public required HirType Returns { get; init; }

    public required HirBlock Body { get; init; }

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitOperator(this);
}
