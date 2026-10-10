using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`let mut? name: Type = value;`</summary>
public sealed class HirLet(HirSpan span, Token? mut, HirBinding binding) : HirStatement(span)
{
    /// <summary>The `mut`, or null.</summary>
    public Token? Mut { get; } = mut;

    public HirBinding Binding { get; } = binding;

    protected override IEnumerable<HirNode?> Parts() => [Binding];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitLet(this);
}
