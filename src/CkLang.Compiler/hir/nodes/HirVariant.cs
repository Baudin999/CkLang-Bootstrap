using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A variant of a data type, `| Circle { r: Int }`, `| Some&lt;T&gt;` or `| None`.</summary>
public sealed class HirVariant(HirSpan span, HirTypeHead<HirVariantParameter> head, HirParameterList<HirFieldDecl>? fields) : HirNode(span), IHirRecord
{
    /// <summary>Its name, and the type parameters of its data type it lists.</summary>
    public HirTypeHead<HirVariantParameter> Head { get; } = head;

    public Token Name => Head.Name;

    public HirParameterList<HirFieldDecl>? Fields { get; } = fields;

    /// <summary>The variant of its data type it declares, with its fields. The resolver writes it.</summary>
    public Slot<Symbol> Declares { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Head, Fields];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Head.Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];
}
