using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`effect Quad { fn four() -&gt; List&lt;byte, size: 4&gt; }`.</summary>
public sealed class HirEffect(HirSpan span, Token name, IReadOnlyList<HirFn> operations) : HirItem(span)
{
    public Token Name { get; } = name;

    public IReadOnlyList<HirFn> Operations { get; } = operations;

    /// <summary>The effect it declares, with its operations. The resolver writes it.</summary>
    public Slot<Symbol> Declares { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [.. Operations];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitEffect(this);
}
