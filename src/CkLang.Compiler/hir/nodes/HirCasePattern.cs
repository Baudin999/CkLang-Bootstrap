using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A case named bare, `None`, a member of a guard, or traits joined, `Area and Sides`; it declares nothing.</summary>
public sealed class HirCasePattern(HirSpan span, Token name, IReadOnlyList<HirJoinedName> joined) : HirBarePattern(span, name, joined)
{
    /// <summary>The case it names, open, which the subject's type settles. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Symbol];

    public override T Accept<T>(IHirPatternVisitor<T> visitor) => visitor.VisitCase(this);
}
