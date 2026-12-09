using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`data Shape { | Circle { r: Int } | Square }`, a union over records.</summary>
public sealed class HirData(HirSpan span, HirTypeHead<HirTypeParameter> head, IReadOnlyList<HirVariant> variants) : HirValueType(span, head)
{
    public IReadOnlyList<HirVariant> Variants { get; } = variants;

    public override CkType Instance(IReadOnlyList<CkType> arguments) =>
        new DataType(Head.Name.Text, arguments) { Parts = DataType.PartsOf(Head.Generics?.Parameters ?? []) };

    /// <summary>The data type it declares, with its variants. The resolver writes it.</summary>
    public Slot<Symbol> Declares { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Head, .. Variants];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Head.Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitData(this);
}
